[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [string]$BuildRoot = $(if ($env:NIOH3_BUILD_ROOT) { $env:NIOH3_BUILD_ROOT } else { 'D:\Nioh3_v080_deliverables' }),
    [double]$MaxCacheGiB = 12.0,
    [double]$MinFreeGiB = 10.0,
    [int]$MaxAgeDays = 7,
    [int]$MinTempAgeHours = 24,
    [switch]$Aggressive,
    [switch]$Quiet,
    [switch]$Json
)

$ErrorActionPreference = 'Stop'

if ($MaxCacheGiB -lt 0) { throw '-MaxCacheGiB cannot be negative.' }
if ($MinFreeGiB -lt 0) { throw '-MinFreeGiB cannot be negative.' }
if ($MaxAgeDays -lt 0) { throw '-MaxAgeDays cannot be negative.' }
if ($MinTempAgeHours -lt 0) { throw '-MinTempAgeHours cannot be negative.' }

$isWindowsHost = if ($null -eq $IsWindows) { $env:OS -eq 'Windows_NT' } else { [bool]$IsWindows }
$pathComparison = if ($isWindowsHost) {
    [System.StringComparison]::OrdinalIgnoreCase
} else {
    [System.StringComparison]::Ordinal
}
$pathComparer = if ($isWindowsHost) {
    [System.StringComparer]::OrdinalIgnoreCase
} else {
    [System.StringComparer]::Ordinal
}

$nowUtc = [DateTime]::UtcNow
$tempCutoffUtc = $nowUtc.AddHours(-$MinTempAgeHours)
$ageCutoffUtc = $nowUtc.AddDays(-$MaxAgeDays)

$script:SkippedCount = 0
$script:ProtectedCount = 0
$script:ReclaimedTotalBytes = [int64]0
$script:RollbackFailed = $false
$script:RollbackErrors = [System.Collections.Generic.List[object]]::new()
$script:StageResults = [System.Collections.Generic.List[object]]::new()

# Directory entry names that indicate a Cargo profile directory.
$cargoProfileMarkerSet = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
foreach ($markerName in @('.cargo-lock', '.cargo-build-lock', 'deps', 'incremental', 'build')) {
    $null = $cargoProfileMarkerSet.Add($markerName)
}

# Exact protected names inside tmp\ (always kept regardless of age or budget).
$protectedTempNames = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
$null = $protectedTempNames.Add('pc3-gpu-cuda-opt')

# Allowlisted leaked temp directory prefixes in <BuildRoot>\tmp\.
$leakedTempPrefixPattern = '^(nioh3-runtime-live-|nioh3-identity-|nioh3-data-t5a-|nioh3-dispatch-window-|nioh3-character-edit-|nioh3-policy-|nioh3-seed-group-|nioh3-packaging-|nioh3-favorites-|nioh3-backup-refresh-|nioh3-completion-|nioh3-runtime-candidate-|nioh-v2-locale-|nioh-log-|pc30001-favorites-|lint-controls-|accessory-category-limit-|manual-yasakani-add-|skill-slot-and-|dlc2-ui-|pc3-packaged-replay-|tlc-|pytest-)'

# Strictly match TLC state-check scratch directories in <BuildRoot>\tools\tla\.
$tlcCheckDirPattern = '^check-[0-9a-f]{32}$'

# Strictly match disposable isolated Cargo targets (or require explicit ownership marker).
$disposableTargetPattern = '^(?:protected-pc30001-\d+-\d+|[a-z0-9][a-z0-9._-]*-target-(?:disposable|isolated|scratch|tmp|test)(?:-[a-z0-9._-]+)?)$'
$disposableTargetMarkerName = '.nioh3-disposable-target'
$primaryTargetNames = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
$null = $primaryTargetNames.Add('tauri-target')
$null = $primaryTargetNames.Add('python-tests')

# Cargo deps artifact patterns (primary + sidecar sharing exact crate and 16-hex hash).
$depsPrimaryPattern = '^(?<crate>.+)-(?<hash>[0-9a-f]{16})\.(?<ext>rlib|rmeta|pdb|exe|dll|o)$'
$depsSidecarPattern = '^(?<crate>.+)-(?<hash>[0-9a-f]{16})\.(?<ext>d|exp|lib)$'
# Generated build artifacts eligible for eviction inside debug\examples\.
$exampleArtifactPattern = '\.(exe|pdb|d|exp|lib|ilk)$'
$cargoCacheTagHeader = '# This file is a cache directory tag created by cargo.'

# Processes that may hold locks or execute binaries inside a Cargo target dir.
$activeCargoProcessNames = @('cargo', 'rustc', 'link')
$activeNiohProcessNames = @('nioh3-studio', 'nioh3-protected-worker', 'nioh3-readonly-worker')
$activeProcessNames = @($activeCargoProcessNames + $activeNiohProcessNames)

if ($isWindowsHost -and -not ('Nioh3.Pruner.Win32Fs' -as [type])) {
    Add-Type -Language CSharp -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32.SafeHandles;

namespace Nioh3.Pruner
{
    public sealed class PinnedDirChain : IDisposable
    {
        private readonly List<SafeFileHandle> _handles;
        private bool _disposed;

        public string CanonicalRoot { get; }
        public string CanonicalContainer { get; }

        internal PinnedDirChain(List<SafeFileHandle> handles, string canonicalRoot, string canonicalContainer)
        {
            _handles = handles;
            CanonicalRoot = canonicalRoot;
            CanonicalContainer = canonicalContainer;
        }

        public void Dispose()
        {
            if (_disposed) return;
            _disposed = true;
            for (int i = _handles.Count - 1; i >= 0; i--)
            {
                try { _handles[i]?.Dispose(); } catch { }
            }
            _handles.Clear();
        }
    }

    public sealed class LockedFileHandle : IDisposable
    {
        private SafeFileHandle _handle;
        private PinnedDirChain _chain;
        private bool _locked;
        private bool _disposed;

        public string FilePath { get; }
        public string CanonicalPath { get; }
        public bool CreatedNew { get; }
        public bool DeleteOnCloseMarked { get; private set; }

        internal LockedFileHandle(
            SafeFileHandle handle,
            PinnedDirChain chain,
            string filePath,
            string canonicalPath,
            bool createdNew,
            bool locked)
        {
            _handle = handle;
            _chain = chain;
            FilePath = filePath;
            CanonicalPath = canonicalPath;
            CreatedNew = createdNew;
            _locked = locked;
        }

        public bool TrySetDeleteOnClose(bool deleteFile, out int win32Error)
        {
            win32Error = 0;
            if (_disposed || _handle == null || _handle.IsInvalid)
            {
                win32Error = Win32Fs.ERROR_INVALID_HANDLE;
                return false;
            }
            bool ok = Win32Fs.SetFileDisposition(_handle, deleteFile, out win32Error);
            if (ok)
            {
                DeleteOnCloseMarked = deleteFile;
            }
            return ok;
        }

        public void Dispose()
        {
            if (_disposed) return;
            _disposed = true;
            if (_locked && _handle != null && !_handle.IsInvalid)
            {
                try { Win32Fs.UnlockAllBytes(_handle); } catch { }
                _locked = false;
            }
            try { _handle?.Dispose(); } catch { }
            _handle = null;
            try { _chain?.Dispose(); } catch { }
            _chain = null;
        }
    }

    public sealed class RollbackEntryResult
    {
        public string Path { get; internal set; }
        public string Operation { get; internal set; }
        public bool Succeeded { get; internal set; }
        public int Win32Error { get; internal set; }
        public string Message { get; internal set; }
    }

    public sealed class UndoResult
    {
        public bool Succeeded { get; internal set; }
        public bool DeleteStillMarked { get; internal set; }
        public bool ReadOnlyStillCleared { get; internal set; }
        public List<RollbackEntryResult> Errors { get; internal set; }

        internal UndoResult()
        {
            Errors = new List<RollbackEntryResult>();
        }
    }

    public sealed class OpenDeleteFileResult : IDisposable
    {
        private SafeFileHandle _handle;
        private bool _disposed;
        private bool _readOnlyCleared;
        private uint _originalAttributes;

        public string Status { get; internal set; }
        public int Win32Error { get; internal set; }
        public string Message { get; internal set; }
        public string CanonicalPath { get; internal set; }
        public long Size { get; internal set; }
        public DateTime LastWriteTimeUtc { get; internal set; }
        public uint Attributes { get; internal set; }
        public bool DeleteMarked { get; private set; }
        public bool HasRollbackFailure { get; private set; }
        public List<RollbackEntryResult> RollbackErrors { get; } = new List<RollbackEntryResult>();

        internal OpenDeleteFileResult(SafeFileHandle handle)
        {
            _handle = handle;
        }

        public bool TryMarkForDelete(out int win32Error)
        {
            win32Error = 0;
            if (_disposed || _handle == null || _handle.IsInvalid)
            {
                win32Error = Win32Fs.ERROR_INVALID_HANDLE;
                return false;
            }
            if ((Attributes & Win32Fs.FILE_ATTRIBUTE_READONLY) != 0 && !_readOnlyCleared)
            {
                _originalAttributes = Attributes;
                uint cleared = Attributes & ~Win32Fs.FILE_ATTRIBUTE_READONLY;
                if (cleared == 0) cleared = Win32Fs.FILE_ATTRIBUTE_NORMAL;
                if (!Win32Fs.SetBasicAttributes(_handle, cleared, out win32Error))
                {
                    return false;
                }
                _readOnlyCleared = true;
            }
            bool ok = Win32Fs.SetFileDisposition(_handle, true, out win32Error);
            if (ok)
            {
                DeleteMarked = true;
            }
            else if (_readOnlyCleared)
            {
                int restoreErr;
                if (Win32Fs.SetBasicAttributes(_handle, _originalAttributes, out restoreErr))
                {
                    _readOnlyCleared = false;
                }
                else
                {
                    HasRollbackFailure = true;
                    RollbackErrors.Add(new RollbackEntryResult
                    {
                        Path = CanonicalPath ?? "",
                        Operation = "RestoreReadOnlyAttribute",
                        Succeeded = false,
                        Win32Error = restoreErr,
                        Message = new Win32Exception(restoreErr).Message
                    });
                }
            }
            return ok;
        }

        public UndoResult TryCancelDelete()
        {
            UndoResult result = new UndoResult { Succeeded = true };
            if (_disposed || _handle == null || _handle.IsInvalid)
            {
                if (DeleteMarked || _readOnlyCleared)
                {
                    result.Succeeded = false;
                    result.DeleteStillMarked = DeleteMarked;
                    result.ReadOnlyStillCleared = _readOnlyCleared;
                    RollbackEntryResult entry = new RollbackEntryResult
                    {
                        Path = CanonicalPath ?? "",
                        Operation = "ValidateHandle",
                        Succeeded = false,
                        Win32Error = Win32Fs.ERROR_INVALID_HANDLE,
                        Message = "Cannot roll back delete/attribute state on disposed or invalid handle."
                    };
                    result.Errors.Add(entry);
                    HasRollbackFailure = true;
                    RollbackErrors.Add(entry);
                }
                return result;
            }
            if (DeleteMarked)
            {
                int err;
                if (Win32Fs.SetFileDisposition(_handle, false, out err))
                {
                    DeleteMarked = false;
                }
                else
                {
                    result.Succeeded = false;
                    result.Errors.Add(new RollbackEntryResult
                    {
                        Path = CanonicalPath ?? "",
                        Operation = "ClearDeleteDisposition",
                        Succeeded = false,
                        Win32Error = err,
                        Message = new Win32Exception(err).Message
                    });
                }
            }
            if (_readOnlyCleared)
            {
                int restoreErr;
                if (Win32Fs.SetBasicAttributes(_handle, _originalAttributes, out restoreErr))
                {
                    _readOnlyCleared = false;
                }
                else
                {
                    result.Succeeded = false;
                    result.Errors.Add(new RollbackEntryResult
                    {
                        Path = CanonicalPath ?? "",
                        Operation = "RestoreReadOnlyAttribute",
                        Succeeded = false,
                        Win32Error = restoreErr,
                        Message = new Win32Exception(restoreErr).Message
                    });
                }
            }
            result.DeleteStillMarked = DeleteMarked;
            result.ReadOnlyStillCleared = _readOnlyCleared;
            if (!result.Succeeded)
            {
                HasRollbackFailure = true;
                RollbackErrors.AddRange(result.Errors);
            }
            return result;
        }

        public void Dispose()
        {
            if (_disposed) return;
            _disposed = true;
            try { _handle?.Dispose(); } catch { }
            _handle = null;
        }
    }

    public sealed class DeleteDirResult
    {
        public string Status { get; set; }
        public int Win32Error { get; set; }
        public string Message { get; set; }
        public bool RollbackFailed { get; set; }
        public int RollbackWin32Error { get; set; }
    }

    public static class Win32Fs
    {
        private const uint GENERIC_READ = 0x80000000;
        private const uint GENERIC_WRITE = 0x40000000;
        private const uint DELETE_ACCESS = 0x00010000;
        private const uint FILE_READ_ATTRIBUTES = 0x00000080;
        private const uint FILE_WRITE_ATTRIBUTES = 0x00000100;

        private const uint FILE_SHARE_READ = 0x00000001;
        private const uint FILE_SHARE_WRITE = 0x00000002;
        private const uint FILE_SHARE_DELETE = 0x00000004;

        private const uint OPEN_EXISTING = 3;
        private const uint OPEN_ALWAYS = 4;

        internal const uint FILE_ATTRIBUTE_READONLY = 0x00000001;
        private const uint FILE_ATTRIBUTE_DIRECTORY = 0x00000010;
        internal const uint FILE_ATTRIBUTE_NORMAL = 0x00000080;
        private const uint FILE_ATTRIBUTE_REPARSE_POINT = 0x00000400;

        private const uint FILE_FLAG_BACKUP_SEMANTICS = 0x02000000;
        private const uint FILE_FLAG_OPEN_REPARSE_POINT = 0x00200000;

        private const uint LOCKFILE_FAIL_IMMEDIATELY = 0x00000001;
        private const uint LOCKFILE_EXCLUSIVE_LOCK = 0x00000002;

        private const int FileBasicInfoClass = 0;
        private const int FileDispositionInfoClass = 4;

        internal const int ERROR_FILE_NOT_FOUND = 2;
        internal const int ERROR_PATH_NOT_FOUND = 3;
        internal const int ERROR_ACCESS_DENIED = 5;
        internal const int ERROR_INVALID_HANDLE = 6;
        internal const int ERROR_SHARING_VIOLATION = 32;
        internal const int ERROR_LOCK_VIOLATION = 33;
        internal const int ERROR_DIR_NOT_EMPTY = 145;
        internal const int ERROR_ALREADY_EXISTS = 183;

        [StructLayout(LayoutKind.Sequential)]
        private struct BY_HANDLE_FILE_INFORMATION
        {
            public uint dwFileAttributes;
            public System.Runtime.InteropServices.ComTypes.FILETIME ftCreationTime;
            public System.Runtime.InteropServices.ComTypes.FILETIME ftLastAccessTime;
            public System.Runtime.InteropServices.ComTypes.FILETIME ftLastWriteTime;
            public uint dwVolumeSerialNumber;
            public uint nFileSizeHigh;
            public uint nFileSizeLow;
            public uint nNumberOfLinks;
            public uint nFileIndexHigh;
            public uint nFileIndexLow;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct FILE_BASIC_INFO
        {
            public long CreationTime;
            public long LastAccessTime;
            public long LastWriteTime;
            public long ChangeTime;
            public uint FileAttributes;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct FILE_DISPOSITION_INFO
        {
            [MarshalAs(UnmanagedType.U1)]
            public bool DeleteFile;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct OVERLAPPED
        {
            public IntPtr Internal;
            public IntPtr InternalHigh;
            public uint Offset;
            public uint OffsetHigh;
            public IntPtr hEvent;
        }

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern SafeFileHandle CreateFileW(
            string lpFileName,
            uint dwDesiredAccess,
            uint dwShareMode,
            IntPtr lpSecurityAttributes,
            uint dwCreationDisposition,
            uint dwFlagsAndAttributes,
            IntPtr hTemplateFile);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool GetFileInformationByHandle(
            SafeFileHandle hFile,
            out BY_HANDLE_FILE_INFORMATION lpFileInformation);

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern uint GetFinalPathNameByHandleW(
            SafeFileHandle hFile,
            StringBuilder lpszFilePath,
            uint cchFilePath,
            uint dwFlags);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool SetFileInformationByHandle(
            SafeFileHandle hFile,
            int FileInformationClass,
            IntPtr lpFileInformation,
            uint dwBufferSize);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool LockFileEx(
            SafeFileHandle hFile,
            uint dwFlags,
            uint dwReserved,
            uint nNumberOfBytesToLockLow,
            uint nNumberOfBytesToLockHigh,
            ref OVERLAPPED lpOverlapped);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool UnlockFileEx(
            SafeFileHandle hFile,
            uint dwReserved,
            uint nNumberOfBytesToUnlockLow,
            uint nNumberOfBytesToUnlockHigh,
            ref OVERLAPPED lpOverlapped);

        internal static bool SetFileDisposition(SafeFileHandle handle, bool deleteFile, out int win32Error)
        {
            win32Error = 0;
            FILE_DISPOSITION_INFO info = new FILE_DISPOSITION_INFO { DeleteFile = deleteFile };
            int size = Marshal.SizeOf<FILE_DISPOSITION_INFO>();
            IntPtr ptr = Marshal.AllocHGlobal(size);
            try
            {
                Marshal.StructureToPtr(info, ptr, false);
                bool ok = SetFileInformationByHandle(handle, FileDispositionInfoClass, ptr, (uint)size);
                if (!ok) win32Error = Marshal.GetLastWin32Error();
                return ok;
            }
            finally
            {
                Marshal.FreeHGlobal(ptr);
            }
        }

        internal static bool SetBasicAttributes(SafeFileHandle handle, uint attributes, out int win32Error)
        {
            win32Error = 0;
            FILE_BASIC_INFO info = new FILE_BASIC_INFO { FileAttributes = attributes };
            int size = Marshal.SizeOf<FILE_BASIC_INFO>();
            IntPtr ptr = Marshal.AllocHGlobal(size);
            try
            {
                Marshal.StructureToPtr(info, ptr, false);
                bool ok = SetFileInformationByHandle(handle, FileBasicInfoClass, ptr, (uint)size);
                if (!ok) win32Error = Marshal.GetLastWin32Error();
                return ok;
            }
            finally
            {
                Marshal.FreeHGlobal(ptr);
            }
        }

        internal static void UnlockAllBytes(SafeFileHandle handle)
        {
            OVERLAPPED ov = new OVERLAPPED();
            UnlockFileEx(handle, 0, uint.MaxValue, uint.MaxValue, ref ov);
        }

        private static string NormalizeFull(string path)
        {
            string full = Path.GetFullPath(path);
            string root = Path.GetPathRoot(full);
            if (!string.IsNullOrEmpty(root) && full.Length > root.Length)
            {
                full = full.TrimEnd('\\', '/');
            }
            return full;
        }

        private static string NormalizeCanonical(string path)
        {
            if (string.IsNullOrEmpty(path)) return path;
            if (path.Length <= 7 && path.StartsWith(@"\\?\", StringComparison.Ordinal) && path.EndsWith(":\\", StringComparison.Ordinal))
            {
                return path;
            }
            return path.TrimEnd('\\');
        }

        private static string EnsureTrailingBackslash(string path)
        {
            return path.EndsWith("\\", StringComparison.Ordinal) ? path : path + "\\";
        }

        public static bool IsCanonicalStrictlyInside(string candidateCanonical, string parentCanonical)
        {
            if (string.IsNullOrEmpty(candidateCanonical) || string.IsNullOrEmpty(parentCanonical)) return false;
            string cand = NormalizeCanonical(candidateCanonical);
            string parent = NormalizeCanonical(parentCanonical);
            string prefix = EnsureTrailingBackslash(parent);
            return cand.StartsWith(prefix, StringComparison.OrdinalIgnoreCase);
        }

        public static bool IsCanonicalEqualOrInside(string candidateCanonical, string parentCanonical)
        {
            if (string.IsNullOrEmpty(candidateCanonical) || string.IsNullOrEmpty(parentCanonical)) return false;
            string cand = NormalizeCanonical(candidateCanonical);
            string parent = NormalizeCanonical(parentCanonical);
            if (string.Equals(cand, parent, StringComparison.OrdinalIgnoreCase)) return true;
            return cand.StartsWith(EnsureTrailingBackslash(parent), StringComparison.OrdinalIgnoreCase);
        }

        private static string GetFinalPath(SafeFileHandle handle, out int win32Error)
        {
            win32Error = 0;
            StringBuilder sb = new StringBuilder(512);
            uint len = GetFinalPathNameByHandleW(handle, sb, (uint)sb.Capacity, 0);
            if (len == 0)
            {
                win32Error = Marshal.GetLastWin32Error();
                return null;
            }
            if (len >= sb.Capacity)
            {
                sb = new StringBuilder((int)len + 2);
                len = GetFinalPathNameByHandleW(handle, sb, (uint)sb.Capacity, 0);
                if (len == 0 || len >= sb.Capacity)
                {
                    win32Error = Marshal.GetLastWin32Error();
                    return null;
                }
            }
            return NormalizeCanonical(sb.ToString(0, (int)len));
        }

        private static DateTime ToUtcDateTime(System.Runtime.InteropServices.ComTypes.FILETIME ft)
        {
            long ticks = (((long)(uint)ft.dwHighDateTime) << 32) | (uint)ft.dwLowDateTime;
            return DateTime.FromFileTimeUtc(ticks);
        }

        private static long ToFileSize(BY_HANDLE_FILE_INFORMATION info)
        {
            return (((long)info.nFileSizeHigh) << 32) | info.nFileSizeLow;
        }

        private static List<string> EnumerateChainSegments(string fullPath)
        {
            List<string> segments = new List<string>();
            string curr = NormalizeFull(fullPath);
            string root = Path.GetPathRoot(curr);
            if (string.IsNullOrEmpty(root))
            {
                throw new IOException("Cannot determine path root for: " + fullPath);
            }
            while (!string.Equals(curr, root, StringComparison.OrdinalIgnoreCase))
            {
                segments.Add(curr);
                string parent = Path.GetDirectoryName(curr);
                if (string.IsNullOrEmpty(parent) || string.Equals(parent, curr, StringComparison.OrdinalIgnoreCase))
                {
                    break;
                }
                curr = NormalizeFull(parent);
            }
            segments.Reverse();
            return segments;
        }

        public static string GetCanonicalDirectoryIfNormal(string dirPath)
        {
            string norm = NormalizeFull(dirPath);
            using (SafeFileHandle h = CreateFileW(
                norm,
                FILE_READ_ATTRIBUTES,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                IntPtr.Zero,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                IntPtr.Zero))
            {
                if (h.IsInvalid)
                {
                    return null;
                }
                BY_HANDLE_FILE_INFORMATION info;
                if (!GetFileInformationByHandle(h, out info))
                {
                    return null;
                }
                if ((info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) == 0 ||
                    (info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0)
                {
                    return null;
                }
                int err;
                return GetFinalPath(h, out err);
            }
        }

        public static PinnedDirChain OpenPinnedChain(string rootPath, string containerPath)
        {
            string normRoot = NormalizeFull(rootPath);
            string normContainer = NormalizeFull(containerPath);

            if (!string.Equals(normRoot, normContainer, StringComparison.OrdinalIgnoreCase) &&
                !normContainer.StartsWith(EnsureTrailingBackslash(normRoot), StringComparison.OrdinalIgnoreCase))
            {
                throw new InvalidOperationException("Container path is outside build root: " + normContainer);
            }

            List<string> segments = EnumerateChainSegments(normContainer);
            List<SafeFileHandle> handles = new List<SafeFileHandle>(segments.Count);
            string canonicalRoot = null;
            string canonicalContainer = null;

            try
            {
                foreach (string seg in segments)
                {
                    SafeFileHandle h = CreateFileW(
                        seg,
                        FILE_READ_ATTRIBUTES,
                        FILE_SHARE_READ | FILE_SHARE_WRITE,
                        IntPtr.Zero,
                        OPEN_EXISTING,
                        FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                        IntPtr.Zero);
                    if (h.IsInvalid)
                    {
                        int err = Marshal.GetLastWin32Error();
                        h.Dispose();
                        throw new Win32Exception(err, "Cannot pin ancestor directory: " + seg);
                    }
                    handles.Add(h);

                    BY_HANDLE_FILE_INFORMATION info;
                    if (!GetFileInformationByHandle(h, out info))
                    {
                        int err = Marshal.GetLastWin32Error();
                        throw new Win32Exception(err, "Cannot inspect ancestor directory: " + seg);
                    }
                    if ((info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) == 0)
                    {
                        throw new IOException("Ancestor path is not a directory: " + seg);
                    }
                    if ((info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0)
                    {
                        throw new IOException("Reparse point detected in ancestor directory chain: " + seg);
                    }

                    if (string.Equals(seg, normRoot, StringComparison.OrdinalIgnoreCase))
                    {
                        int err;
                        canonicalRoot = GetFinalPath(h, out err);
                        if (string.IsNullOrEmpty(canonicalRoot))
                        {
                            throw new Win32Exception(err, "Cannot resolve canonical path for build root: " + seg);
                        }
                    }
                    if (string.Equals(seg, normContainer, StringComparison.OrdinalIgnoreCase))
                    {
                        int err;
                        canonicalContainer = GetFinalPath(h, out err);
                        if (string.IsNullOrEmpty(canonicalContainer))
                        {
                            throw new Win32Exception(err, "Cannot resolve canonical path for container: " + seg);
                        }
                    }
                }

                if (string.IsNullOrEmpty(canonicalRoot) || string.IsNullOrEmpty(canonicalContainer))
                {
                    throw new IOException("Failed to pin build root and container handles.");
                }
                if (!IsCanonicalEqualOrInside(canonicalContainer, canonicalRoot))
                {
                    throw new IOException("Canonical container escaped canonical build root.");
                }

                return new PinnedDirChain(handles, canonicalRoot, canonicalContainer);
            }
            catch
            {
                for (int i = handles.Count - 1; i >= 0; i--)
                {
                    try { handles[i]?.Dispose(); } catch { }
                }
                throw;
            }
        }

        public static LockedFileHandle OpenAndLockCargoFile(
            string filePath,
            string rootPath,
            bool createIfMissing,
            bool allowDelete)
        {
            string normFile = NormalizeFull(filePath);
            string parentDir = Path.GetDirectoryName(normFile);
            if (string.IsNullOrEmpty(parentDir))
            {
                throw new IOException("Lock file has no parent directory: " + normFile);
            }

            PinnedDirChain chain = OpenPinnedChain(rootPath, parentDir);
            SafeFileHandle handle = null;
            bool locked = false;
            try
            {
                uint desiredAccess = GENERIC_READ | GENERIC_WRITE | (allowDelete ? DELETE_ACCESS : 0);
                uint shareMode = FILE_SHARE_READ | FILE_SHARE_WRITE;
                uint disposition = createIfMissing ? OPEN_ALWAYS : OPEN_EXISTING;
                uint flags = FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT;

                handle = CreateFileW(normFile, desiredAccess, shareMode, IntPtr.Zero, disposition, flags, IntPtr.Zero);
                int createErr = Marshal.GetLastWin32Error();
                if (handle.IsInvalid)
                {
                    throw new Win32Exception(createErr, "Cannot open Cargo lock file: " + normFile);
                }
                bool createdNew = createIfMissing && createErr != ERROR_ALREADY_EXISTS;

                BY_HANDLE_FILE_INFORMATION info;
                if (!GetFileInformationByHandle(handle, out info))
                {
                    int err = Marshal.GetLastWin32Error();
                    throw new Win32Exception(err, "Cannot inspect Cargo lock file: " + normFile);
                }
                if ((info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) != 0)
                {
                    throw new IOException("Cargo lock path is a directory: " + normFile);
                }
                if ((info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0)
                {
                    throw new IOException("Cargo lock path is a reparse point: " + normFile);
                }

                int pathErr;
                string canonicalFile = GetFinalPath(handle, out pathErr);
                if (string.IsNullOrEmpty(canonicalFile))
                {
                    throw new Win32Exception(pathErr, "Cannot resolve canonical path for lock file: " + normFile);
                }
                if (!IsCanonicalStrictlyInside(canonicalFile, chain.CanonicalRoot) ||
                    !IsCanonicalStrictlyInside(canonicalFile, chain.CanonicalContainer))
                {
                    throw new IOException("Cargo lock file escaped pinned parent/root: " + normFile);
                }

                OVERLAPPED ov = new OVERLAPPED();
                if (!LockFileEx(handle, LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY, 0, uint.MaxValue, uint.MaxValue, ref ov))
                {
                    int lockErr = Marshal.GetLastWin32Error();
                    throw new Win32Exception(lockErr, "Cargo lock file is already locked: " + normFile);
                }
                locked = true;

                return new LockedFileHandle(handle, chain, normFile, canonicalFile, createdNew, locked);
            }
            catch
            {
                if (locked && handle != null && !handle.IsInvalid)
                {
                    try { UnlockAllBytes(handle); } catch { }
                }
                try { handle?.Dispose(); } catch { }
                try { chain?.Dispose(); } catch { }
                throw;
            }
        }

        public static OpenDeleteFileResult OpenFileForDelete(
            PinnedDirChain chain,
            string filePath,
            string canonicalAllowedSubroot,
            bool readOnlyWhatIf)
        {
            string normFile = NormalizeFull(filePath);
            uint desiredAccess = readOnlyWhatIf
                ? FILE_READ_ATTRIBUTES
                : (DELETE_ACCESS | FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES);
            uint shareMode = readOnlyWhatIf
                ? (FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
                : 0;

            SafeFileHandle h = CreateFileW(
                normFile,
                desiredAccess,
                shareMode,
                IntPtr.Zero,
                OPEN_EXISTING,
                FILE_FLAG_OPEN_REPARSE_POINT,
                IntPtr.Zero);
            if (h.IsInvalid)
            {
                int err = Marshal.GetLastWin32Error();
                h.Dispose();
                string status = (err == ERROR_FILE_NOT_FOUND || err == ERROR_PATH_NOT_FOUND) ? "Missing" : "OpenFailed";
                return new OpenDeleteFileResult(null)
                {
                    Status = status,
                    Win32Error = err,
                    Message = new Win32Exception(err).Message
                };
            }

            try
            {
                BY_HANDLE_FILE_INFORMATION info;
                if (!GetFileInformationByHandle(h, out info))
                {
                    int err = Marshal.GetLastWin32Error();
                    h.Dispose();
                    return new OpenDeleteFileResult(null)
                    {
                        Status = "StatFailed",
                        Win32Error = err,
                        Message = new Win32Exception(err).Message
                    };
                }
                if ((info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0)
                {
                    h.Dispose();
                    return new OpenDeleteFileResult(null)
                    {
                        Status = "ReparsePoint",
                        Win32Error = 0,
                        Message = "Target file is a reparse point."
                    };
                }
                if ((info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) != 0)
                {
                    h.Dispose();
                    return new OpenDeleteFileResult(null)
                    {
                        Status = "NotAFile",
                        Win32Error = 0,
                        Message = "Target path is a directory."
                    };
                }

                int pathErr;
                string canonical = GetFinalPath(h, out pathErr);
                if (string.IsNullOrEmpty(canonical))
                {
                    h.Dispose();
                    return new OpenDeleteFileResult(null)
                    {
                        Status = "PathCheckFailed",
                        Win32Error = pathErr,
                        Message = new Win32Exception(pathErr).Message
                    };
                }
                if (!IsCanonicalStrictlyInside(canonical, chain.CanonicalRoot) ||
                    !IsCanonicalStrictlyInside(canonical, chain.CanonicalContainer) ||
                    (!string.IsNullOrEmpty(canonicalAllowedSubroot) && !IsCanonicalStrictlyInside(canonical, canonicalAllowedSubroot)))
                {
                    h.Dispose();
                    return new OpenDeleteFileResult(null)
                    {
                        Status = "OutsideRoot",
                        Win32Error = 0,
                        Message = "Canonical file path is outside pinned root/subroot: " + canonical
                    };
                }

                return new OpenDeleteFileResult(h)
                {
                    Status = "Ok",
                    Win32Error = 0,
                    Message = "",
                    CanonicalPath = canonical,
                    Size = ToFileSize(info),
                    LastWriteTimeUtc = ToUtcDateTime(info.ftLastWriteTime),
                    Attributes = info.dwFileAttributes
                };
            }
            catch (Exception ex)
            {
                h.Dispose();
                return new OpenDeleteFileResult(null)
                {
                    Status = "Error",
                    Win32Error = 0,
                    Message = ex.Message
                };
            }
        }

        public static DeleteDirResult DeleteEmptyDirectory(
            string rootPath,
            string dirPath,
            string canonicalAllowedSubroot,
            bool allowEqualAllowedSubroot)
        {
            string normDir = NormalizeFull(dirPath);
            string parentDir = Path.GetDirectoryName(normDir);
            if (string.IsNullOrEmpty(parentDir))
            {
                return new DeleteDirResult { Status = "OutsideRoot", Message = "Directory has no parent." };
            }

            PinnedDirChain chain;
            try
            {
                chain = OpenPinnedChain(rootPath, parentDir);
            }
            catch (Exception ex)
            {
                return new DeleteDirResult { Status = "PinFailed", Message = ex.Message };
            }

            using (chain)
            using (SafeFileHandle h = CreateFileW(
                normDir,
                DELETE_ACCESS | FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES,
                0,
                IntPtr.Zero,
                OPEN_EXISTING,
                FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
                IntPtr.Zero))
            {
                if (h.IsInvalid)
                {
                    int err = Marshal.GetLastWin32Error();
                    string status = (err == ERROR_FILE_NOT_FOUND || err == ERROR_PATH_NOT_FOUND) ? "Missing" : "OpenFailed";
                    return new DeleteDirResult { Status = status, Win32Error = err, Message = new Win32Exception(err).Message };
                }

                BY_HANDLE_FILE_INFORMATION info;
                if (!GetFileInformationByHandle(h, out info))
                {
                    int err = Marshal.GetLastWin32Error();
                    return new DeleteDirResult { Status = "StatFailed", Win32Error = err, Message = new Win32Exception(err).Message };
                }
                if ((info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0)
                {
                    return new DeleteDirResult { Status = "ReparsePoint", Message = "Directory is a reparse point." };
                }
                if ((info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) == 0)
                {
                    return new DeleteDirResult { Status = "NotADirectory", Message = "Path is not a directory." };
                }

                int pathErr;
                string canonical = GetFinalPath(h, out pathErr);
                if (string.IsNullOrEmpty(canonical))
                {
                    return new DeleteDirResult { Status = "PathCheckFailed", Win32Error = pathErr, Message = new Win32Exception(pathErr).Message };
                }
                bool allowedOk = allowEqualAllowedSubroot
                    ? IsCanonicalEqualOrInside(canonical, canonicalAllowedSubroot)
                    : IsCanonicalStrictlyInside(canonical, canonicalAllowedSubroot);
                if (!IsCanonicalStrictlyInside(canonical, chain.CanonicalRoot) ||
                    !IsCanonicalStrictlyInside(canonical, chain.CanonicalContainer) ||
                    !allowedOk)
                {
                    return new DeleteDirResult { Status = "OutsideRoot", Message = "Canonical directory escaped pinned root/subroot: " + canonical };
                }

                bool readOnlyCleared = false;
                uint origAttrs = info.dwFileAttributes;
                if ((origAttrs & FILE_ATTRIBUTE_READONLY) != 0)
                {
                    uint cleared = origAttrs & ~FILE_ATTRIBUTE_READONLY;
                    if (cleared == 0) cleared = FILE_ATTRIBUTE_NORMAL;
                    int attrErr;
                    if (!SetBasicAttributes(h, cleared, out attrErr))
                    {
                        return new DeleteDirResult { Status = "DeleteFailed", Win32Error = attrErr, Message = new Win32Exception(attrErr).Message };
                    }
                    readOnlyCleared = true;
                }

                int dispErr;
                if (!SetFileDisposition(h, true, out dispErr))
                {
                    bool rollbackFailed = false;
                    int rollbackErr = 0;
                    string message = new Win32Exception(dispErr).Message;
                    if (readOnlyCleared)
                    {
                        int restoreErr;
                        if (!SetBasicAttributes(h, origAttrs, out restoreErr))
                        {
                            rollbackFailed = true;
                            rollbackErr = restoreErr;
                            message = message + " (RestoreReadOnlyAttribute failed: win32=" + restoreErr + ", " + new Win32Exception(restoreErr).Message + ")";
                        }
                    }
                    string status = (dispErr == ERROR_DIR_NOT_EMPTY) ? "NotEmpty" : "DeleteFailed";
                    return new DeleteDirResult
                    {
                        Status = status,
                        Win32Error = dispErr,
                        Message = message,
                        RollbackFailed = rollbackFailed,
                        RollbackWin32Error = rollbackErr
                    };
                }

                return new DeleteDirResult { Status = "Deleted", Win32Error = 0, Message = "" };
            }
        }
    }
}
'@
}

function Get-NormalizedFullPath {
    param([string]$Path)
    $full = [System.IO.Path]::GetFullPath($Path)
    $root = [System.IO.Path]::GetPathRoot($full)
    if ($full.Length -gt $root.Length) {
        return $full.TrimEnd([char[]]@('\', '/'))
    }
    return $full
}

function Test-PathStrictlyInside {
    param(
        [string]$CandidatePath,
        [string]$ParentPath
    )
    if ([string]::IsNullOrWhiteSpace($CandidatePath) -or [string]::IsNullOrWhiteSpace($ParentPath)) {
        return $false
    }
    $cand = Get-NormalizedFullPath -Path $CandidatePath
    $parent = Get-NormalizedFullPath -Path $ParentPath
    $prefix = if ($parent.EndsWith([System.IO.Path]::DirectorySeparatorChar)) {
        $parent
    } else {
        $parent + [System.IO.Path]::DirectorySeparatorChar
    }
    return $cand.StartsWith($prefix, $pathComparison)
}

function Get-ReparsePointStatus {
    param([string]$Path)
    try {
        $attr = [System.IO.File]::GetAttributes($Path)
        if (($attr -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
            return 'ReparsePoint'
        }
        return 'Normal'
    } catch {
        return 'Error'
    }
}

function Test-IsReparsePoint {
    param([string]$Path)
    return ((Get-ReparsePointStatus -Path $Path) -ne 'Normal')
}

function Test-PathChainHasReparsePoint {
    param([string]$Path)
    if ([string]::IsNullOrWhiteSpace($Path)) {
        return $true
    }
    try {
        $curr = Get-NormalizedFullPath -Path $Path
    } catch {
        return $true
    }
    while ($true) {
        $status = Get-ReparsePointStatus -Path $curr
        if ($status -ne 'Normal') {
            return $true
        }
        $parent = [System.IO.Path]::GetDirectoryName($curr)
        if ([string]::IsNullOrWhiteSpace($parent) -or [string]::Equals($parent, $curr, $pathComparison)) {
            return $false
        }
        $curr = $parent
    }
}

function Test-IsProtectedFilePath {
    param(
        [string]$FilePath,
        [string]$RootFull,
        [switch]$ProtectAnyExeUnderRelease
    )
    if ([string]::IsNullOrWhiteSpace($FilePath)) {
        return $true
    }
    $fileName = [System.IO.Path]::GetFileName($FilePath)
    if ($fileName.EndsWith('.patch', [System.StringComparison]::OrdinalIgnoreCase) -or
        $fileName.EndsWith('_RECEIPT.json', [System.StringComparison]::OrdinalIgnoreCase)) {
        return $true
    }
    if ($fileName.EndsWith('.exe', [System.StringComparison]::OrdinalIgnoreCase)) {
        $parentDir = [System.IO.Path]::GetDirectoryName($FilePath)
        if (-not [string]::IsNullOrWhiteSpace($parentDir)) {
            $parentName = [System.IO.Path]::GetFileName($parentDir)
            if ([string]::Equals($parentName, 'release', [System.StringComparison]::OrdinalIgnoreCase)) {
                return $true
            }
            if ($ProtectAnyExeUnderRelease) {
                $relPath = if (-not [string]::IsNullOrWhiteSpace($RootFull) -and (Test-PathStrictlyInside -CandidatePath $FilePath -ParentPath $RootFull)) {
                    $normRoot = Get-NormalizedFullPath -Path $RootFull
                    $normFile = Get-NormalizedFullPath -Path $FilePath
                    $normFile.Substring($normRoot.Length).TrimStart([char[]]@('\', '/'))
                } else {
                    $FilePath
                }
                $relDir = [System.IO.Path]::GetDirectoryName($relPath)
                if (-not [string]::IsNullOrWhiteSpace($relDir)) {
                    foreach ($segment in $relDir.Split([char[]]@('\', '/'), [System.StringSplitOptions]::RemoveEmptyEntries)) {
                        if ([string]::Equals($segment, 'release', [System.StringComparison]::OrdinalIgnoreCase)) {
                            return $true
                        }
                    }
                }
            }
        }
    }
    return $false
}

function Test-TreeProtected {
    param(
        [string]$DirPath,
        [Nullable[DateTime]]$CutoffUtc,
        [string]$RootFull,
        [switch]$CheckProtectedTempName,
        [switch]$AllowNestedReparse,
        [System.Collections.Generic.HashSet[string]]$IgnoreFileMtimePaths = $null,
        [System.Collections.Generic.HashSet[string]]$IgnoreDirMtimePaths = $null
    )
    if ($CheckProtectedTempName) {
        $name = [System.IO.Path]::GetFileName($DirPath)
        if ($protectedTempNames.Contains($name)) {
            return $true
        }
    }

    if (Test-PathChainHasReparsePoint -Path $DirPath) {
        return $true
    }

    try {
        $normRootDir = Get-NormalizedFullPath -Path $DirPath
        $rootInfo = [System.IO.DirectoryInfo]::new($DirPath)
        $skipRootMtime = ($null -ne $IgnoreDirMtimePaths -and $IgnoreDirMtimePaths.Contains($normRootDir))
        if (-not $skipRootMtime -and $null -ne $CutoffUtc -and $rootInfo.LastWriteTimeUtc -ge $CutoffUtc) {
            return $true
        }
    } catch {
        return $true
    }

    # Fail-closed recursive inspection: IgnoreInaccessible = $false and no swallowed errors.
    $stack = [System.Collections.Generic.Stack[string]]::new()
    $stack.Push($DirPath)
    $enumOpts = [System.IO.EnumerationOptions]::new()
    $enumOpts.RecurseSubdirectories = $false
    $enumOpts.IgnoreInaccessible = $false
    $enumOpts.AttributesToSkip = [System.IO.FileAttributes]::None

    while ($stack.Count -gt 0) {
        $curr = $stack.Pop()
        $currStatus = Get-ReparsePointStatus -Path $curr
        if ($currStatus -eq 'Error') {
            return $true
        }
        if ($currStatus -eq 'ReparsePoint') {
            if ($AllowNestedReparse -and -not [string]::Equals($curr, $DirPath, $pathComparison)) {
                continue
            }
            return $true
        }

        try {
            $files = [System.IO.Directory]::EnumerateFiles($curr, '*', $enumOpts)
            foreach ($file in $files) {
                $fileStatus = Get-ReparsePointStatus -Path $file
                if ($fileStatus -eq 'Error') {
                    return $true
                }
                if ($fileStatus -eq 'ReparsePoint') {
                    if ($AllowNestedReparse) {
                        continue
                    }
                    return $true
                }
                if (Test-IsProtectedFilePath -FilePath $file -RootFull $RootFull -ProtectAnyExeUnderRelease) {
                    return $true
                }
                if ($null -ne $CutoffUtc) {
                    $normFile = Get-NormalizedFullPath -Path $file
                    $skipFileMtime = ($null -ne $IgnoreFileMtimePaths -and $IgnoreFileMtimePaths.Contains($normFile))
                    if (-not $skipFileMtime) {
                        $fi = [System.IO.FileInfo]::new($file)
                        if ($fi.LastWriteTimeUtc -ge $CutoffUtc) {
                            return $true
                        }
                    }
                }
            }

            $subs = [System.IO.Directory]::EnumerateDirectories($curr, '*', $enumOpts)
            foreach ($sub in $subs) {
                $subStatus = Get-ReparsePointStatus -Path $sub
                if ($subStatus -eq 'Error') {
                    return $true
                }
                if ($subStatus -eq 'ReparsePoint') {
                    if ($AllowNestedReparse) {
                        continue
                    }
                    return $true
                }
                if ($null -ne $CutoffUtc) {
                    $normSub = Get-NormalizedFullPath -Path $sub
                    $skipSubMtime = ($null -ne $IgnoreDirMtimePaths -and $IgnoreDirMtimePaths.Contains($normSub))
                    if (-not $skipSubMtime) {
                        $si = [System.IO.DirectoryInfo]::new($sub)
                        if ($si.LastWriteTimeUtc -ge $CutoffUtc) {
                            return $true
                        }
                    }
                }
                $stack.Push($sub)
            }
        } catch {
            # Fail closed on any IO, UnauthorizedAccess, or enumeration error.
            return $true
        }
    }

    return $false
}

function Get-DirectorySizeNoReparse {
    param([string]$Path)
    $total = [int64]0
    if (-not (Test-Path -LiteralPath $Path -PathType Container)) {
        return $total
    }
    if (Test-PathChainHasReparsePoint -Path $Path) {
        return $total
    }
    $stack = [System.Collections.Generic.Stack[string]]::new()
    $stack.Push($Path)
    $enumOpts = [System.IO.EnumerationOptions]::new()
    $enumOpts.RecurseSubdirectories = $false
    $enumOpts.IgnoreInaccessible = $true
    $enumOpts.AttributesToSkip = [System.IO.FileAttributes]::ReparsePoint
    while ($stack.Count -gt 0) {
        $dir = $stack.Pop()
        if ((Get-ReparsePointStatus -Path $dir) -ne 'Normal') {
            continue
        }
        try {
            foreach ($file in [System.IO.Directory]::EnumerateFiles($dir, '*', $enumOpts)) {
                if ((Get-ReparsePointStatus -Path $file) -ne 'Normal') {
                    continue
                }
                try {
                    $fi = [System.IO.FileInfo]::new($file)
                    $total += $fi.Length
                } catch {}
            }
            foreach ($sub in [System.IO.Directory]::EnumerateDirectories($dir, '*', $enumOpts)) {
                if ((Get-ReparsePointStatus -Path $sub) -eq 'Normal') {
                    $stack.Push($sub)
                }
            }
        } catch {}
    }
    return $total
}

function Get-TrackedCacheBytes {
    param([string]$RootFull)
    $total = [int64]0
    $buildCacheDir = Join-Path $RootFull 'build-cache'
    if (Test-Path -LiteralPath $buildCacheDir -PathType Container) {
        if (Test-PathChainHasReparsePoint -Path $buildCacheDir) {
            Write-Warning "Skipping reparse-point build-cache directory during size accounting: $buildCacheDir"
            $script:SkippedCount++
        } else {
            $total += Get-DirectorySizeNoReparse -Path $buildCacheDir
        }
    }
    $tmpDir = Join-Path $RootFull 'tmp'
    if (Test-Path -LiteralPath $tmpDir -PathType Container) {
        if (Test-PathChainHasReparsePoint -Path $tmpDir) {
            Write-Warning "Skipping reparse-point tmp directory during size accounting: $tmpDir"
            $script:SkippedCount++
        } else {
            $total += Get-DirectorySizeNoReparse -Path $tmpDir
        }
    }
    $toolsDir = Join-Path $RootFull 'tools'
    $tlaDir = Join-Path $toolsDir 'tla'
    if (Test-Path -LiteralPath $toolsDir -PathType Container) {
        if (Test-PathChainHasReparsePoint -Path $toolsDir) {
            Write-Warning "Skipping reparse-point tools directory during size accounting: $toolsDir"
            $script:SkippedCount++
        } elseif (Test-Path -LiteralPath $tlaDir -PathType Container) {
            if (Test-PathChainHasReparsePoint -Path $tlaDir) {
                Write-Warning "Skipping reparse-point tools\tla directory during size accounting: $tlaDir"
                $script:SkippedCount++
            } else {
                try {
                    foreach ($entry in [System.IO.Directory]::EnumerateDirectories($tlaDir)) {
                        $name = [System.IO.Path]::GetFileName($entry)
                        if ($name -match $tlcCheckDirPattern) {
                            if ((Get-ReparsePointStatus -Path $entry) -ne 'Normal') {
                                $script:SkippedCount++
                            } else {
                                $total += Get-DirectorySizeNoReparse -Path $entry
                            }
                        }
                    }
                } catch {
                    Write-Warning "Cannot enumerate tools\tla during size accounting: $($_.Exception.Message)"
                    $script:SkippedCount++
                }
            }
        }
    }
    return $total
}

function Get-VolumeFreeBytes {
    param([string]$RootFull)
    try {
        $volumeRoot = [System.IO.Path]::GetPathRoot($RootFull)
        if ([string]::IsNullOrWhiteSpace($volumeRoot)) { return [int64]0 }
        $drive = [System.IO.DriveInfo]::new($volumeRoot)
        return [int64]$drive.AvailableFreeSpace
    } catch {
        Write-Warning "Cannot read free space for ${RootFull}: $($_.Exception.Message)"
        return [int64]0
    }
}

function Get-ActiveProcessStatus {
    $records = [System.Collections.Generic.List[object]]::new()
    $uncertain = $false
    $reason = ''

    try {
        $procs = @(Get-Process -Name $activeProcessNames -ErrorAction SilentlyContinue)
    } catch {
        return [pscustomobject]@{
            Processes = $records
            Uncertain = $true
            Reason    = "Unable to enumerate active processes: $($_.Exception.Message)"
        }
    }

    if ($procs.Count -eq 0) {
        return [pscustomobject]@{
            Processes = $records
            Uncertain = $false
            Reason    = ''
        }
    }

    if (-not $isWindowsHost) {
        return [pscustomobject]@{
            Processes = $records
            Uncertain = $true
            Reason    = 'Active Cargo/Rust/linker/Nioh3 process detected on non-Windows host; target ownership uncertain.'
        }
    }

    $wmiByPid = @{}
    try {
        $filter = ($procs | ForEach-Object { "ProcessId=$($_.Id)" }) -join ' OR '
        $wmiProcs = @(Get-CimInstance -ClassName Win32_Process -Filter $filter -ErrorAction Stop)
        foreach ($wp in $wmiProcs) {
            $wmiByPid[[int]$wp.ProcessId] = $wp
        }
    } catch {
        return [pscustomobject]@{
            Processes = $records
            Uncertain = $true
            Reason    = "Unable to read Win32_Process metadata for active processes: $($_.Exception.Message)"
        }
    }

    foreach ($proc in $procs) {
        $procId = [int]$proc.Id
        $name = [string]$proc.ProcessName
        if (-not $wmiByPid.ContainsKey($procId)) {
            $uncertain = $true
            $reason = "Missing Win32_Process metadata for $name (pid=$procId)."
            continue
        }
        $wp = $wmiByPid[$procId]
        $exePath = [string]$wp.ExecutablePath
        $cmdLine = [string]$wp.CommandLine
        $isCargoFamily = $activeCargoProcessNames -contains $name.ToLowerInvariant()

        if ($isCargoFamily) {
            if ([string]::IsNullOrWhiteSpace($cmdLine)) {
                $uncertain = $true
                $reason = "Unreadable command line for active $name (pid=$procId)."
            }
        } else {
            if ([string]::IsNullOrWhiteSpace($exePath) -and [string]::IsNullOrWhiteSpace($cmdLine)) {
                $uncertain = $true
                $reason = "Unreadable executable/command line for active $name (pid=$procId)."
            }
        }

        $records.Add([pscustomobject]@{
            ProcessId      = $procId
            Name           = $name
            IsCargoFamily  = $isCargoFamily
            ExecutablePath = $exePath
            CommandLine    = $cmdLine
        })
    }

    return [pscustomobject]@{
        Processes = $records
        Uncertain = $uncertain
        Reason    = $reason
    }
}

function Test-ProcessBlocksTarget {
    param(
        [pscustomobject]$ProcessStatus,
        [string]$TargetDir
    )
    if ($ProcessStatus.Uncertain) {
        return [pscustomobject]@{ Blocked = $true; Reason = $ProcessStatus.Reason }
    }
    $targetNorm = Get-NormalizedFullPath -Path $TargetDir
    $targetSlash = $targetNorm.Replace('\', '/')

    foreach ($p in $ProcessStatus.Processes) {
        $exe = [string]$p.ExecutablePath
        $cmd = [string]$p.CommandLine
        if ((-not [string]::IsNullOrWhiteSpace($exe)) -and
            ($exe.IndexOf($targetNorm, $pathComparison) -ge 0 -or $exe.IndexOf($targetSlash, $pathComparison) -ge 0)) {
            return [pscustomobject]@{ Blocked = $true; Reason = "Active $($p.Name) (pid=$($p.ProcessId)) executable matches target." }
        }
        if ((-not [string]::IsNullOrWhiteSpace($cmd)) -and
            ($cmd.IndexOf($targetNorm, $pathComparison) -ge 0 -or $cmd.IndexOf($targetSlash, $pathComparison) -ge 0)) {
            return [pscustomobject]@{ Blocked = $true; Reason = "Active $($p.Name) (pid=$($p.ProcessId)) command line references target." }
        }
        if ($p.IsCargoFamily) {
            $procNameLower = $p.Name.ToLowerInvariant()
            if ($procNameLower -eq 'cargo') {
                # Cargo may inherit CARGO_TARGET_DIR from environment without passing --target-dir.
                if ($cmd -notmatch '--target-dir(?:=|\s+)') {
                    return [pscustomobject]@{ Blocked = $true; Reason = "Active cargo (pid=$($p.ProcessId)) has no explicit --target-dir; ownership uncertain." }
                }
            } elseif ($procNameLower -eq 'rustc') {
                if ($cmd -notmatch '--out-dir(?:=|\s+)') {
                    return [pscustomobject]@{ Blocked = $true; Reason = "Active rustc (pid=$($p.ProcessId)) has no explicit --out-dir; ownership uncertain." }
                }
            } elseif ($procNameLower -eq 'link') {
                if ($cmd -notmatch '(?i)/OUT:') {
                    return [pscustomobject]@{ Blocked = $true; Reason = "Active link (pid=$($p.ProcessId)) has no explicit /OUT:; ownership uncertain." }
                }
            }
        }
    }

    return [pscustomobject]@{ Blocked = $false; Reason = '' }
}

function Test-HasCargoCacheTag {
    param([string]$TagPath)
    if (-not (Test-Path -LiteralPath $TagPath -PathType Leaf)) {
        return $false
    }
    if ((Get-ReparsePointStatus -Path $TagPath) -ne 'Normal') {
        return $false
    }
    try {
        $fs = [System.IO.File]::Open(
            $TagPath,
            [System.IO.FileMode]::Open,
            [System.IO.FileAccess]::Read,
            [System.IO.FileShare]::ReadWrite
        )
        try {
            $buf = New-Object byte[] 512
            $read = $fs.Read($buf, 0, $buf.Length)
            if ($read -le 0) {
                return $false
            }
            $text = [System.Text.Encoding]::UTF8.GetString($buf, 0, $read)
            return $text.Contains($cargoCacheTagHeader, [System.StringComparison]::Ordinal)
        } finally {
            $fs.Dispose()
        }
    } catch {
        return $false
    }
}

function Test-HasPositiveCargoOwnership {
    param([string]$DirPath)
    if ((Get-ReparsePointStatus -Path $DirPath) -ne 'Normal') {
        return $false
    }
    $name = [System.IO.Path]::GetFileName($DirPath)
    if ([string]::Equals($name, 'tauri-target', [System.StringComparison]::OrdinalIgnoreCase)) {
        return $true
    }
    if (Test-HasCargoCacheTag -TagPath (Join-Path $DirPath 'CACHEDIR.TAG')) {
        return $true
    }
    foreach ($markerName in @('.rustc_info.json', $disposableTargetMarkerName)) {
        $markerPath = Join-Path $DirPath $markerName
        if ((Test-Path -LiteralPath $markerPath -PathType Leaf) -and
            ((Get-ReparsePointStatus -Path $markerPath) -eq 'Normal')) {
            return $true
        }
    }
    return $false
}

function Add-RollbackErrors {
    param(
        [object[]]$Errors,
        [string]$Context
    )
    $script:RollbackFailed = $true
    $parts = [System.Collections.Generic.List[string]]::new()
    foreach ($e in $Errors) {
        $obj = [pscustomobject]@{
            context    = $Context
            path       = [string]$e.path
            operation  = [string]$e.operation
            win32Error = [int]$e.win32Error
            message    = [string]$e.message
        }
        $script:RollbackErrors.Add($obj)
        $parts.Add("$($obj.path) [$($obj.operation) win32=$($obj.win32Error)]")
    }
    $detail = if ($parts.Count -gt 0) { $parts -join '; ' } else { 'unknown rollback error' }
    Write-Warning "Rollback FAILED ($Context): $detail"
}

function Get-CargoProfileIndicatorStatus {
    param([string]$DirPath)
    if ((Get-ReparsePointStatus -Path $DirPath) -ne 'Normal') {
        return 'Error'
    }
    $enumOpts = [System.IO.EnumerationOptions]::new()
    $enumOpts.RecurseSubdirectories = $false
    $enumOpts.IgnoreInaccessible = $false
    $enumOpts.AttributesToSkip = [System.IO.FileAttributes]::None
    $enumerator = $null
    try {
        $enumerator = [System.IO.Directory]::EnumerateFileSystemEntries($DirPath, '*', $enumOpts).GetEnumerator()
        while ($enumerator.MoveNext()) {
            $name = [System.IO.Path]::GetFileName($enumerator.Current)
            if ($cargoProfileMarkerSet.Contains($name)) {
                return 'Profile'
            }
        }
        return 'NotProfile'
    } catch {
        return 'Error'
    } finally {
        if ($null -ne $enumerator) {
            try { $enumerator.Dispose() } catch {}
        }
    }
}

function Test-IsCoveredProfilePath {
    param(
        [string]$CandidatePath,
        [string]$TargetRoot,
        [System.Collections.Generic.HashSet[string]]$CoveredProfileDirs
    )
    $normCand = Get-NormalizedFullPath -Path $CandidatePath
    $normRoot = Get-NormalizedFullPath -Path $TargetRoot
    if ([string]::Equals($normCand, $normRoot, $pathComparison)) {
        return $true
    }
    foreach ($covered in $CoveredProfileDirs) {
        if ([string]::Equals($normCand, $covered, $pathComparison) -or
            (Test-PathStrictlyInside -CandidatePath $normCand -ParentPath $covered)) {
            return $true
        }
    }
    return $false
}

function Get-CargoTargetProfileDirs {
    param([string]$TargetDir)
    $targetNorm = Get-NormalizedFullPath -Path $TargetDir
    $profiles = [System.Collections.Generic.List[string]]::new()
    $seen = [System.Collections.Generic.HashSet[string]]::new($pathComparer)
    $enumOpts = [System.IO.EnumerationOptions]::new()
    $enumOpts.RecurseSubdirectories = $false
    $enumOpts.IgnoreInaccessible = $false
    $enumOpts.AttributesToSkip = [System.IO.FileAttributes]::None

    foreach ($p in @('debug', 'release')) {
        $candidate = Join-Path $targetNorm $p
        if (Test-Path -LiteralPath $candidate) {
            if ((Get-ReparsePointStatus -Path $candidate) -ne 'Normal') {
                return $null
            }
            if (Test-Path -LiteralPath $candidate -PathType Container) {
                $norm = Get-NormalizedFullPath -Path $candidate
                if ($seen.Add($norm)) { $profiles.Add($norm) }
            }
        }
    }

    $subEnum = $null
    try {
        $subEnum = [System.IO.Directory]::EnumerateDirectories($targetNorm, '*', $enumOpts).GetEnumerator()
        while ($subEnum.MoveNext()) {
            $sub = $subEnum.Current
            $subName = [System.IO.Path]::GetFileName($sub)
            if ([string]::Equals($subName, 'debug', [System.StringComparison]::OrdinalIgnoreCase) -or
                [string]::Equals($subName, 'release', [System.StringComparison]::OrdinalIgnoreCase)) {
                continue
            }
            if ((Get-ReparsePointStatus -Path $sub) -ne 'Normal') {
                return $null
            }
            $subStatus = Get-CargoProfileIndicatorStatus -DirPath $sub
            if ($subStatus -eq 'Error') {
                return $null
            }
            if ($subStatus -eq 'Profile') {
                $norm = Get-NormalizedFullPath -Path $sub
                if ($seen.Add($norm)) { $profiles.Add($norm) }
                continue
            }
            # Non-profile direct child may be a target-triple directory (<triple>\<profile>).
            $nestedEnum = $null
            try {
                $nestedEnum = [System.IO.Directory]::EnumerateDirectories($sub, '*', $enumOpts).GetEnumerator()
                while ($nestedEnum.MoveNext()) {
                    $nested = $nestedEnum.Current
                    $nestedName = [System.IO.Path]::GetFileName($nested)
                    if ((Get-ReparsePointStatus -Path $nested) -ne 'Normal') {
                        return $null
                    }
                    if ([string]::Equals($nestedName, 'debug', [System.StringComparison]::OrdinalIgnoreCase) -or
                        [string]::Equals($nestedName, 'release', [System.StringComparison]::OrdinalIgnoreCase)) {
                        $norm = Get-NormalizedFullPath -Path $nested
                        if ($seen.Add($norm)) { $profiles.Add($norm) }
                        continue
                    }
                    $nestedStatus = Get-CargoProfileIndicatorStatus -DirPath $nested
                    if ($nestedStatus -eq 'Error') {
                        return $null
                    }
                    if ($nestedStatus -eq 'Profile') {
                        $norm = Get-NormalizedFullPath -Path $nested
                        if ($seen.Add($norm)) { $profiles.Add($norm) }
                    }
                }
            } finally {
                if ($null -ne $nestedEnum) {
                    try { $nestedEnum.Dispose() } catch {}
                }
            }
        }
    } catch {
        return $null
    } finally {
        if ($null -ne $subEnum) {
            try { $subEnum.Dispose() } catch {}
        }
    }

    return ,$profiles.ToArray()
}

function Enter-CargoTargetLock {
    param(
        [string]$TargetDir,
        [string]$RootFull,
        [switch]$CreateMissingLocks,
        [switch]$AllowDeleteOnLock,
        [bool]$IsWhatIf
    )
    $targetNorm = Get-NormalizedFullPath -Path $TargetDir
    if (-not (Test-PathStrictlyInside -CandidatePath $targetNorm -ParentPath $RootFull)) {
        return $null
    }
    if (Test-PathChainHasReparsePoint -Path $targetNorm) {
        return $null
    }

    $profileDirs = Get-CargoTargetProfileDirs -TargetDir $targetNorm
    if ($null -eq $profileDirs) {
        return $null
    }
    foreach ($profileDir in $profileDirs) {
        if (Test-PathChainHasReparsePoint -Path $profileDir) {
            return $null
        }
    }

    $targetPin = $null
    $handles = [System.Collections.Generic.List[object]]::new()
    $lockPaths = [System.Collections.Generic.HashSet[string]]::new($pathComparer)
    $createdLockPaths = [System.Collections.Generic.HashSet[string]]::new($pathComparer)
    $createdLockDirs = [System.Collections.Generic.HashSet[string]]::new($pathComparer)
    $lockDirs = [System.Collections.Generic.HashSet[string]]::new($pathComparer)
    $coveredProfileDirs = [System.Collections.Generic.HashSet[string]]::new($pathComparer)
    $null = $lockDirs.Add($targetNorm)

    try {
        if ($isWindowsHost) {
            $targetPin = [Nioh3.Pruner.Win32Fs]::OpenPinnedChain($RootFull, $targetNorm)
        }

        $lockSpecs = [System.Collections.Generic.List[object]]::new()
        $dirsToLock = [System.Collections.Generic.List[string]]::new()
        $dirsToLock.Add($targetNorm)
        foreach ($pd in $profileDirs) {
            $dirsToLock.Add($pd)
        }

        foreach ($dir in $dirsToLock) {
            $cargoLock = Join-Path $dir '.cargo-lock'
            $lockSpecs.Add([pscustomobject]@{
                Path            = $cargoLock
                CreateIfMissing = ([bool]$CreateMissingLocks -and -not $IsWhatIf)
            })
            $buildLock = Join-Path $dir '.cargo-build-lock'
            if (Test-Path -LiteralPath $buildLock) {
                if ((Get-ReparsePointStatus -Path $buildLock) -ne 'Normal' -or -not (Test-Path -LiteralPath $buildLock -PathType Leaf)) {
                    throw "Cargo build lock entry is invalid or redirected: $buildLock"
                }
                $lockSpecs.Add([pscustomobject]@{
                    Path            = $buildLock
                    CreateIfMissing = $false
                })
            }
        }

        # Lock existing lock files FIRST before creating any missing .cargo-lock files so a
        # contended target never gets newly created lock files or refreshed directory mtimes.
        $orderedLockSpecs = @(
            $lockSpecs | Sort-Object @{ Expression = { -not (Test-Path -LiteralPath $_.Path -PathType Leaf) } }
        )

        foreach ($spec in $orderedLockSpecs) {
            $lockFile = $spec.Path
            $exists = Test-Path -LiteralPath $lockFile -PathType Leaf
            if (-not $exists -and -not $spec.CreateIfMissing) {
                continue
            }
            if ($exists -and (Test-PathChainHasReparsePoint -Path $lockFile)) {
                throw "Lock file path chain contains a reparse point: $lockFile"
            }
            if ($isWindowsHost) {
                $lh = [Nioh3.Pruner.Win32Fs]::OpenAndLockCargoFile(
                    $lockFile,
                    $RootFull,
                    [bool]$spec.CreateIfMissing,
                    [bool]$AllowDeleteOnLock
                )
                $handles.Add($lh)
                $normLockFile = Get-NormalizedFullPath -Path $lockFile
                $null = $lockPaths.Add($normLockFile)
                $parentDir = Get-NormalizedFullPath -Path ([System.IO.Path]::GetDirectoryName($lockFile))
                if (-not [string]::Equals($parentDir, $targetNorm, $pathComparison)) {
                    $null = $coveredProfileDirs.Add($parentDir)
                }
                if ($lh.CreatedNew) {
                    $null = $createdLockPaths.Add($normLockFile)
                    $null = $createdLockDirs.Add($parentDir)
                }
                while ($parentDir.Length -ge $targetNorm.Length -and (Test-PathStrictlyInside -CandidatePath $parentDir -ParentPath $RootFull)) {
                    $null = $lockDirs.Add($parentDir)
                    if ([string]::Equals($parentDir, $targetNorm, $pathComparison)) { break }
                    $nextParent = [System.IO.Path]::GetDirectoryName($parentDir)
                    if ([string]::IsNullOrWhiteSpace($nextParent)) { break }
                    $parentDir = Get-NormalizedFullPath -Path $nextParent
                }
            } else {
                $mode = if ($spec.CreateIfMissing) { [System.IO.FileMode]::OpenOrCreate } else { [System.IO.FileMode]::Open }
                $stream = [System.IO.File]::Open(
                    $lockFile,
                    $mode,
                    [System.IO.FileAccess]::ReadWrite,
                    [System.IO.FileShare]::ReadWrite
                )
                try {
                    $stream.Lock(0, [int64]::MaxValue)
                } catch {
                    $stream.Dispose()
                    throw
                }
                $handles.Add($stream)
                $normLockFile = Get-NormalizedFullPath -Path $lockFile
                $null = $lockPaths.Add($normLockFile)
                $parentDir = Get-NormalizedFullPath -Path ([System.IO.Path]::GetDirectoryName($lockFile))
                if (-not [string]::Equals($parentDir, $targetNorm, $pathComparison)) {
                    $null = $coveredProfileDirs.Add($parentDir)
                }
                while ($parentDir.Length -ge $targetNorm.Length -and (Test-PathStrictlyInside -CandidatePath $parentDir -ParentPath $RootFull)) {
                    $null = $lockDirs.Add($parentDir)
                    if ([string]::Equals($parentDir, $targetNorm, $pathComparison)) { break }
                    $nextParent = [System.IO.Path]::GetDirectoryName($parentDir)
                    if ([string]::IsNullOrWhiteSpace($nextParent)) { break }
                    $parentDir = Get-NormalizedFullPath -Path $nextParent
                }
            }
        }

        # Never return a successful mutation lock context with zero held locks.
        if (-not $IsWhatIf -and $handles.Count -eq 0) {
            throw "No Cargo target/profile lock could be acquired for: $targetNorm"
        }
    } catch {
        foreach ($h in $handles) {
            if ($isWindowsHost -and $AllowDeleteOnLock -and $h.PSObject.Properties['CreatedNew'] -and $h.CreatedNew) {
                $cleanupErr = 0
                if (-not $h.TrySetDeleteOnClose($true, [ref]$cleanupErr)) {
                    Write-Warning "Failed to clean up newly created lock file after lock failure: $($h.FilePath) (win32=$cleanupErr)"
                }
            }
            try { $h.Dispose() } catch {}
        }
        if ($null -ne $targetPin) {
            try { $targetPin.Dispose() } catch {}
        }
        return $null
    }

    return [pscustomobject]@{
        TargetDir          = $targetNorm
        Handles            = $handles
        LockPaths          = $lockPaths
        CreatedLockPaths   = $createdLockPaths
        CreatedLockDirs    = $createdLockDirs
        LockDirs           = $lockDirs
        CoveredProfileDirs = $coveredProfileDirs
        TargetPin          = $targetPin
        IsWhatIfReadOnly   = ($IsWhatIf -and $handles.Count -eq 0)
    }
}

function Set-CargoLockDeleteOnClose {
    param([pscustomobject]$LockContext)
    if ($null -eq $LockContext -or -not $isWindowsHost) {
        return [pscustomobject]@{
            Succeeded      = $false
            RollbackFailed = $false
            MarkedCount    = 0
            Errors         = @()
        }
    }
    $marked = [System.Collections.Generic.List[object]]::new()
    $errors = [System.Collections.Generic.List[object]]::new()
    foreach ($h in $LockContext.Handles) {
        $win32Err = 0
        if (-not $h.TrySetDeleteOnClose($true, [ref]$win32Err)) {
            $markPath = if ($h.PSObject.Properties['FilePath']) { [string]$h.FilePath } else { '<unknown>' }
            $errors.Add([pscustomobject]@{
                path       = $markPath
                operation  = 'MarkLockDeleteOnClose'
                win32Error = $win32Err
                message    = "Failed to mark Cargo lock file for delete-on-close (win32=$win32Err)."
            })
            $rollbackFailed = $false
            foreach ($prev in $marked) {
                $undoErr = 0
                if (-not $prev.TrySetDeleteOnClose($false, [ref]$undoErr)) {
                    $rollbackFailed = $true
                    $prevPath = if ($prev.PSObject.Properties['FilePath']) { [string]$prev.FilePath } else { '<unknown>' }
                    $errors.Add([pscustomobject]@{
                        path       = $prevPath
                        operation  = 'UndoLockDeleteOnClose'
                        win32Error = $undoErr
                        message    = "Failed to roll back lock delete-on-close (win32=$undoErr); DeleteOnCloseMarked remains true."
                    })
                }
            }
            return [pscustomobject]@{
                Succeeded      = $false
                RollbackFailed = $rollbackFailed
                MarkedCount    = $marked.Count
                Errors         = @($errors)
            }
        }
        $marked.Add($h)
    }
    return [pscustomobject]@{
        Succeeded      = ($marked.Count -gt 0)
        RollbackFailed = $false
        MarkedCount    = $marked.Count
        Errors         = @()
    }
}

function Invoke-AtomicHandleMark {
    param([object[]]$Handles)
    $marked = [System.Collections.Generic.List[object]]::new()
    $errors = [System.Collections.Generic.List[object]]::new()
    $rollbackFailed = $false

    foreach ($h in $Handles) {
        $win32Err = 0
        if (-not $h.TryMarkForDelete([ref]$win32Err)) {
            $failPath = if ($h.PSObject.Properties['CanonicalPath'] -and -not [string]::IsNullOrEmpty([string]$h.CanonicalPath)) {
                [string]$h.CanonicalPath
            } else {
                '<unknown>'
            }
            $errors.Add([pscustomobject]@{
                path       = $failPath
                operation  = 'MarkForDelete'
                win32Error = $win32Err
                message    = "Failed to mark file for delete-on-close (win32=$win32Err)."
            })
            if ($h.PSObject.Properties['HasRollbackFailure'] -and $h.HasRollbackFailure -and $h.PSObject.Properties['RollbackErrors']) {
                $rollbackFailed = $true
                foreach ($re in $h.RollbackErrors) {
                    $errors.Add([pscustomobject]@{
                        path       = [string]$re.Path
                        operation  = [string]$re.Operation
                        win32Error = [int]$re.Win32Error
                        message    = [string]$re.Message
                    })
                }
            }
            foreach ($prev in $marked) {
                $undoRes = $prev.TryCancelDelete()
                if ($null -eq $undoRes -or -not $undoRes.Succeeded) {
                    $rollbackFailed = $true
                    if ($null -ne $undoRes -and $null -ne $undoRes.Errors -and $undoRes.Errors.Count -gt 0) {
                        foreach ($re in $undoRes.Errors) {
                            $errors.Add([pscustomobject]@{
                                path       = [string]$re.Path
                                operation  = [string]$re.Operation
                                win32Error = [int]$re.Win32Error
                                message    = [string]$re.Message
                            })
                        }
                    } else {
                        $prevPath = if ($prev.PSObject.Properties['CanonicalPath']) { [string]$prev.CanonicalPath } else { '<unknown>' }
                        $errors.Add([pscustomobject]@{
                            path       = $prevPath
                            operation  = 'UndoMarkForDelete'
                            win32Error = 0
                            message    = 'Rollback returned failure without structured error details.'
                        })
                    }
                }
            }
            return [pscustomobject]@{
                Succeeded      = $false
                RollbackFailed = $rollbackFailed
                MarkedCount    = $marked.Count
                Errors         = @($errors)
            }
        }
        $marked.Add($h)
    }

    return [pscustomobject]@{
        Succeeded      = $true
        RollbackFailed = $false
        MarkedCount    = $marked.Count
        Errors         = @()
    }
}

function Exit-CargoTargetLock {
    param([pscustomobject]$LockContext)
    if ($null -eq $LockContext) {
        return
    }
    foreach ($h in $LockContext.Handles) {
        if ($null -ne $h) {
            try { $h.Dispose() } catch {}
        }
    }
    if ($null -ne $LockContext.TargetPin) {
        try { $LockContext.TargetPin.Dispose() } catch {}
    }
}

function Test-IsDisposableTargetCandidate {
    param([string]$DirPath)
    $name = [System.IO.Path]::GetFileName($DirPath)
    if ($primaryTargetNames.Contains($name)) {
        return $false
    }
    if ($name -match $disposableTargetPattern) {
        return $true
    }
    $markerPath = Join-Path $DirPath $disposableTargetMarkerName
    if ((Test-Path -LiteralPath $markerPath -PathType Leaf) -and
        ((Get-ReparsePointStatus -Path $markerPath) -eq 'Normal')) {
        return $true
    }
    return $false
}

function Remove-FileSafely {
    param(
        [string]$FilePath,
        [string]$AllowedSubroot,
        [string]$ActionLabel,
        [string]$RootFull,
        [System.Collections.Generic.HashSet[string]]$PreservePaths = $null,
        [switch]$ProtectAnyExeUnderRelease
    )
    if (-not (Test-PathStrictlyInside -CandidatePath $FilePath -ParentPath $AllowedSubroot) -or
        -not (Test-PathStrictlyInside -CandidatePath $FilePath -ParentPath $RootFull)) {
        $script:ProtectedCount++
        return [int64]0
    }
    $normFile = Get-NormalizedFullPath -Path $FilePath
    if ($null -ne $PreservePaths -and $PreservePaths.Contains($normFile)) {
        return [int64]0
    }
    if (-not (Test-Path -LiteralPath $normFile -PathType Leaf)) {
        return [int64]0
    }
    if (Test-IsProtectedFilePath -FilePath $normFile -RootFull $RootFull -ProtectAnyExeUnderRelease:$ProtectAnyExeUnderRelease) {
        $script:ProtectedCount++
        return [int64]0
    }

    if (-not $isWindowsHost) {
        if (Test-PathChainHasReparsePoint -Path $normFile) {
            Write-Warning "Skipping file with reparse point in path chain: $normFile"
            $script:SkippedCount++
            return [int64]0
        }
        $size = [int64]0
        try { $size = ([System.IO.FileInfo]::new($normFile)).Length } catch { $script:SkippedCount++; return [int64]0 }
        if (-not $PSCmdlet.ShouldProcess($normFile, $ActionLabel)) {
            if ($WhatIfPreference) { return $size }
            $script:SkippedCount++
            return [int64]0
        }
        try {
            [System.IO.File]::Delete($normFile)
            return $size
        } catch {
            Write-Warning "Skipping file: $normFile ($($_.Exception.Message))"
            $script:SkippedCount++
            return [int64]0
        }
    }

    $parentDir = [System.IO.Path]::GetDirectoryName($normFile)
    if ([string]::IsNullOrWhiteSpace($parentDir)) {
        $script:SkippedCount++
        return [int64]0
    }

    $chain = $null
    $openRes = $null
    try {
        try {
            $chain = [Nioh3.Pruner.Win32Fs]::OpenPinnedChain($RootFull, $parentDir)
        } catch {
            Write-Warning "Skipping file with unstable/redirected ancestor chain: $normFile ($($_.Exception.Message))"
            $script:SkippedCount++
            return [int64]0
        }
        $canonicalAllowed = [Nioh3.Pruner.Win32Fs]::GetCanonicalDirectoryIfNormal($AllowedSubroot)
        if ([string]::IsNullOrEmpty($canonicalAllowed)) {
            Write-Warning "Skipping file because allowed subroot is invalid or redirected: $AllowedSubroot"
            $script:SkippedCount++
            return [int64]0
        }

        $openRes = [Nioh3.Pruner.Win32Fs]::OpenFileForDelete($chain, $normFile, $canonicalAllowed, [bool]$WhatIfPreference)
        if ($openRes.Status -eq 'Missing') {
            return [int64]0
        }
        if ($openRes.Status -ne 'Ok') {
            Write-Warning "Skipping file ($($openRes.Status)): $normFile ($($openRes.Message))"
            $script:SkippedCount++
            return [int64]0
        }

        if (-not $PSCmdlet.ShouldProcess($normFile, $ActionLabel)) {
            if ($WhatIfPreference) {
                return [int64]$openRes.Size
            }
            $script:SkippedCount++
            return [int64]0
        }

        $win32Err = 0
        if (-not $openRes.TryMarkForDelete([ref]$win32Err)) {
            if ($openRes.HasRollbackFailure) {
                $rbList = @($openRes.RollbackErrors | ForEach-Object {
                    [pscustomobject]@{
                        path       = [string]$_.Path
                        operation  = [string]$_.Operation
                        win32Error = [int]$_.Win32Error
                        message    = [string]$_.Message
                    }
                })
                Add-RollbackErrors -Errors $rbList -Context "file:$normFile"
            }
            Write-Warning "Skipping locked/unwritable file: $normFile (win32=$win32Err)"
            $script:SkippedCount++
            return [int64]0
        }
        return [int64]$openRes.Size
    } finally {
        if ($null -ne $openRes) { try { $openRes.Dispose() } catch {} }
        if ($null -ne $chain) { try { $chain.Dispose() } catch {} }
    }
}

function Remove-DirectorySafely {
    param(
        [string]$DirPath,
        [string]$AllowedSubroot,
        [string]$ActionLabel,
        [string]$RootFull,
        [System.Collections.Generic.HashSet[string]]$PreservePaths = $null,
        [System.Collections.Generic.HashSet[string]]$ExpectedNonEmptyDirs = $null,
        [System.Collections.Generic.HashSet[string]]$DeferredPinnedDirs = $null,
        [System.Collections.Generic.HashSet[string]]$CoveredProfileDirs = $null,
        $AllRemoved = $null
    )
    if ($null -ne $AllRemoved) {
        $AllRemoved.Value = $false
    }
    if (-not (Test-PathStrictlyInside -CandidatePath $DirPath -ParentPath $AllowedSubroot) -or
        -not (Test-PathStrictlyInside -CandidatePath $DirPath -ParentPath $RootFull)) {
        $script:ProtectedCount++
        return [int64]0
    }
    $normDir = Get-NormalizedFullPath -Path $DirPath
    if (-not (Test-Path -LiteralPath $normDir -PathType Container)) {
        if ($null -ne $AllRemoved) { $AllRemoved.Value = $true }
        return [int64]0
    }
    if (Test-PathChainHasReparsePoint -Path $normDir) {
        Write-Warning "Skipping directory with reparse point in path chain: $normDir"
        $script:SkippedCount++
        return [int64]0
    }

    if (-not $PSCmdlet.ShouldProcess($normDir, $ActionLabel)) {
        if ($WhatIfPreference) {
            return (Get-DirectorySizeNoReparse -Path $normDir)
        }
        $script:SkippedCount++
        return [int64]0
    }

    $canonicalAllowed = $null
    if ($isWindowsHost) {
        $canonicalAllowed = [Nioh3.Pruner.Win32Fs]::GetCanonicalDirectoryIfNormal($AllowedSubroot)
        if ([string]::IsNullOrEmpty($canonicalAllowed)) {
            Write-Warning "Skipping directory because allowed subroot is invalid or redirected: $AllowedSubroot"
            $script:SkippedCount++
            return [int64]0
        }
    }

    # Walk bottom-up explicitly without following or deleting reparse points.
    # Every file and empty-directory deletion is bound to a verified handle with pinned ancestors.
    $reclaimed = [int64]0
    $hadIncomplete = $false
    $stack = [System.Collections.Generic.Stack[object]]::new()
    $stack.Push([pscustomobject]@{ Path = $normDir; Expanded = $false })
    $enumOpts = [System.IO.EnumerationOptions]::new()
    $enumOpts.RecurseSubdirectories = $false
    $enumOpts.IgnoreInaccessible = $false
    $enumOpts.AttributesToSkip = [System.IO.FileAttributes]::None

    while ($stack.Count -gt 0) {
        $item = $stack.Pop()
        $curr = Get-NormalizedFullPath -Path $item.Path
        if (-not (Test-PathStrictlyInside -CandidatePath $curr -ParentPath $AllowedSubroot) -or
            -not (Test-PathStrictlyInside -CandidatePath $curr -ParentPath $RootFull)) {
            $script:ProtectedCount++
            $hadIncomplete = $true
            continue
        }
        if (Test-PathChainHasReparsePoint -Path $curr) {
            Write-Warning "Skipping directory with reparse point in path chain: $curr"
            $script:SkippedCount++
            $hadIncomplete = $true
            continue
        }
        if ($null -ne $CoveredProfileDirs -and -not (Test-IsCoveredProfilePath -CandidatePath $curr -TargetRoot $normDir -CoveredProfileDirs $CoveredProfileDirs)) {
            $profStatus = Get-CargoProfileIndicatorStatus -DirPath $curr
            if ($profStatus -ne 'NotProfile') {
                Write-Warning "Skipping uncovered or newly appearing Cargo profile directory ($profStatus): $curr"
                $script:SkippedCount++
                $hadIncomplete = $true
                continue
            }
        }

        if (-not $item.Expanded) {
            $stack.Push([pscustomobject]@{ Path = $curr; Expanded = $true })
            try {
                foreach ($sub in [System.IO.Directory]::EnumerateDirectories($curr, '*', $enumOpts)) {
                    $subStatus = Get-ReparsePointStatus -Path $sub
                    if ($subStatus -ne 'Normal') {
                        Write-Warning "Skipping nested reparse point or unreadable directory: $sub"
                        $script:SkippedCount++
                        $hadIncomplete = $true
                    } else {
                        $stack.Push([pscustomobject]@{ Path = $sub; Expanded = $false })
                    }
                }
            } catch {
                Write-Warning "Cannot enumerate directory: $curr ($($_.Exception.Message))"
                $script:SkippedCount++
                $hadIncomplete = $true
            }
            continue
        }

        $chain = $null
        try {
            if ($isWindowsHost) {
                try {
                    $chain = [Nioh3.Pruner.Win32Fs]::OpenPinnedChain($RootFull, $curr)
                } catch {
                    Write-Warning "Skipping directory with unstable/redirected ancestor chain: $curr ($($_.Exception.Message))"
                    $script:SkippedCount++
                    $hadIncomplete = $true
                    continue
                }
                if (-not [Nioh3.Pruner.Win32Fs]::IsCanonicalStrictlyInside($chain.CanonicalContainer, $canonicalAllowed)) {
                    Write-Warning "Skipping directory whose canonical path escaped allowed subroot: $curr"
                    $script:SkippedCount++
                    $hadIncomplete = $true
                    continue
                }
            }

            $fileEnum = $null
            try {
                $fileEnum = [System.IO.Directory]::EnumerateFiles($curr, '*', $enumOpts).GetEnumerator()
                while ($fileEnum.MoveNext()) {
                    $file = $fileEnum.Current
                    $normFile = Get-NormalizedFullPath -Path $file
                    if ($null -ne $PreservePaths -and $PreservePaths.Contains($normFile)) {
                        continue
                    }
                    if ($null -ne $CoveredProfileDirs) {
                        $leafName = [System.IO.Path]::GetFileName($normFile)
                        if ([string]::Equals($leafName, '.cargo-lock', [System.StringComparison]::OrdinalIgnoreCase) -or
                            [string]::Equals($leafName, '.cargo-build-lock', [System.StringComparison]::OrdinalIgnoreCase)) {
                            Write-Warning "Skipping uncovered Cargo lock file during Stage 3 traversal: $normFile"
                            $script:SkippedCount++
                            $hadIncomplete = $true
                            continue
                        }
                    }
                    if (Test-IsProtectedFilePath -FilePath $normFile -RootFull $RootFull -ProtectAnyExeUnderRelease) {
                        $script:ProtectedCount++
                        $hadIncomplete = $true
                        continue
                    }

                    if ($isWindowsHost) {
                        $openRes = [Nioh3.Pruner.Win32Fs]::OpenFileForDelete($chain, $normFile, $canonicalAllowed, $false)
                        try {
                            if ($openRes.Status -eq 'Missing') {
                                continue
                            }
                            if ($openRes.Status -ne 'Ok') {
                                Write-Warning "Skipping file ($($openRes.Status)): $normFile ($($openRes.Message))"
                                $script:SkippedCount++
                                $hadIncomplete = $true
                                continue
                            }
                            $win32Err = 0
                            if ($openRes.TryMarkForDelete([ref]$win32Err)) {
                                $reclaimed += [int64]$openRes.Size
                            } else {
                                if ($openRes.HasRollbackFailure) {
                                    $rbList = @($openRes.RollbackErrors | ForEach-Object {
                                        [pscustomobject]@{
                                            path       = [string]$_.Path
                                            operation  = [string]$_.Operation
                                            win32Error = [int]$_.Win32Error
                                            message    = [string]$_.Message
                                        }
                                    })
                                    Add-RollbackErrors -Errors $rbList -Context "file:$normFile"
                                    $hadIncomplete = $true
                                    break
                                }
                                Write-Warning "Skipping locked/unwritable file: $normFile (win32=$win32Err)"
                                $script:SkippedCount++
                                $hadIncomplete = $true
                            }
                        } finally {
                            $openRes.Dispose()
                        }
                    } else {
                        if (Test-PathChainHasReparsePoint -Path $normFile) {
                            Write-Warning "Skipping nested reparse point or redirected file: $normFile"
                            $script:SkippedCount++
                            $hadIncomplete = $true
                            continue
                        }
                        $size = [int64]0
                        try { $size = ([System.IO.FileInfo]::new($normFile)).Length } catch { $script:SkippedCount++; $hadIncomplete = $true; continue }
                        try {
                            [System.IO.File]::Delete($normFile)
                            $reclaimed += $size
                        } catch {
                            Write-Warning "Skipping file: $normFile ($($_.Exception.Message))"
                            $script:SkippedCount++
                            $hadIncomplete = $true
                        }
                    }
                }
            } finally {
                if ($null -ne $fileEnum) {
                    try { $fileEnum.Dispose() } catch {}
                }
            }
        } catch {
            Write-Warning "Cannot enumerate files in: $curr ($($_.Exception.Message))"
            $script:SkippedCount++
            $hadIncomplete = $true
            continue
        } finally {
            if ($null -ne $chain) {
                try { $chain.Dispose() } catch {}
            }
        }

        if ($script:RollbackFailed) {
            $hadIncomplete = $true
            break
        }

        if ($null -ne $DeferredPinnedDirs -and $DeferredPinnedDirs.Contains($curr)) {
            # Directory handle is currently pinned without FILE_SHARE_DELETE; defer empty-dir
            # teardown until after lock and pin handles are released (do not mark incomplete).
            continue
        }

        if ($isWindowsHost) {
            $delRes = [Nioh3.Pruner.Win32Fs]::DeleteEmptyDirectory($RootFull, $curr, $canonicalAllowed, $false)
            if ($delRes.RollbackFailed) {
                Add-RollbackErrors -Errors @([pscustomobject]@{
                    path       = $curr
                    operation  = 'RestoreDirReadOnlyAttribute'
                    win32Error = [int]$delRes.RollbackWin32Error
                    message    = [string]$delRes.Message
                }) -Context "dir:$curr"
                $hadIncomplete = $true
                break
            }
            if ($delRes.Status -eq 'Deleted' -or $delRes.Status -eq 'Missing') {
                # Cleanly removed (or already gone).
            } elseif ($delRes.Status -eq 'NotEmpty' -and $null -ne $ExpectedNonEmptyDirs -and $ExpectedNonEmptyDirs.Contains($curr)) {
                # Expected to remain until held lock files are closed.
            } else {
                if ($delRes.Status -ne 'NotEmpty') {
                    Write-Warning "Skipping directory ($($delRes.Status)): $curr ($($delRes.Message))"
                    $script:SkippedCount++
                }
                $hadIncomplete = $true
            }
        } else {
            try {
                if (Test-PathChainHasReparsePoint -Path $curr) {
                    $script:SkippedCount++
                    $hadIncomplete = $true
                    continue
                }
                $remaining = [System.Linq.Enumerable]::Any([System.IO.Directory]::EnumerateFileSystemEntries($curr))
                if (-not $remaining) {
                    [System.IO.Directory]::Delete($curr, $false)
                } elseif ($null -eq $ExpectedNonEmptyDirs -or -not $ExpectedNonEmptyDirs.Contains($curr)) {
                    $hadIncomplete = $true
                }
            } catch {
                Write-Warning "Skipping non-empty or locked directory: $curr ($($_.Exception.Message))"
                $script:SkippedCount++
                $hadIncomplete = $true
            }
        }
    }

    if ($null -ne $AllRemoved) {
        $AllRemoved.Value = (-not $hadIncomplete)
    }
    return $reclaimed
}

function Get-DepsHashSets {
    param(
        [string]$DepsDir,
        [string]$RootFull,
        [DateTime]$CutoffUtc,
        [Nullable[DateTime]]$AgeCutoffUtc = $null
    )
    if (Test-PathChainHasReparsePoint -Path $DepsDir) {
        return $null
    }

    $setsByKey = [System.Collections.Generic.Dictionary[string, object]]::new($pathComparer)
    $enumOpts = [System.IO.EnumerationOptions]::new()
    $enumOpts.RecurseSubdirectories = $false
    $enumOpts.IgnoreInaccessible = $false
    $enumOpts.AttributesToSkip = [System.IO.FileAttributes]::None

    try {
        foreach ($file in [System.IO.Directory]::EnumerateFiles($DepsDir, '*', $enumOpts)) {
            $name = [System.IO.Path]::GetFileName($file)
            $isPrimary = $false
            $isSidecar = $false
            if ($name -match $depsPrimaryPattern) {
                $isPrimary = $true
            } elseif ($name -match $depsSidecarPattern) {
                $isSidecar = $true
            } else {
                continue
            }

            $crate = $Matches['crate']
            $hash = $Matches['hash']
            $ext = $Matches['ext'].ToLowerInvariant()
            $key = "$crate|$hash"

            if (-not $setsByKey.ContainsKey($key)) {
                $setsByKey[$key] = [pscustomobject]@{
                    Key               = $key
                    Crate             = $crate
                    Hash              = $hash
                    Primaries         = [System.Collections.Generic.List[object]]::new()
                    Sidecars          = [System.Collections.Generic.List[object]]::new()
                    PrimaryExtensions = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
                    MaxLastWrite      = [DateTime]::MinValue
                    AnyRecent         = $false
                    AllOlderThanAge   = $true
                    HasProtected      = $false
                    Unsafe            = $false
                }
            }
            $setObj = $setsByKey[$key]

            $fileStatus = Get-ReparsePointStatus -Path $file
            if ($fileStatus -ne 'Normal') {
                $setObj.Unsafe = $true
                continue
            }

            if (Test-IsProtectedFilePath -FilePath $file -RootFull $RootFull) {
                $setObj.HasProtected = $true
            }

            try {
                $fi = [System.IO.FileInfo]::new($file)
                $lw = $fi.LastWriteTimeUtc
            } catch {
                $setObj.Unsafe = $true
                continue
            }

            if ($lw -gt $setObj.MaxLastWrite) {
                $setObj.MaxLastWrite = $lw
            }
            if ($lw -ge $CutoffUtc) {
                $setObj.AnyRecent = $true
            }
            if ($null -ne $AgeCutoffUtc -and $lw -ge $AgeCutoffUtc) {
                $setObj.AllOlderThanAge = $false
            }

            $entry = [pscustomobject]@{
                Path      = $file
                Name      = $name
                Ext       = $ext
                LastWrite = $lw
            }
            if ($isPrimary) {
                $setObj.Primaries.Add($entry)
                $null = $setObj.PrimaryExtensions.Add($ext)
            } elseif ($isSidecar) {
                $setObj.Sidecars.Add($entry)
            }
        }
    } catch {
        Write-Warning "Cannot safely enumerate deps directory: $DepsDir ($($_.Exception.Message))"
        return $null
    }

    return $setsByKey
}

function Remove-DepsHashSetAtomically {
    param(
        [pscustomobject]$HashSet,
        [string]$DepsDir,
        [string]$RootFull,
        [DateTime]$CutoffUtc,
        [Nullable[DateTime]]$AgeCutoffUtc,
        [string]$PrimaryLabel,
        [string]$SidecarLabel,
        [System.Collections.Generic.HashSet[string]]$PreservePaths = $null
    )
    if ($HashSet.Unsafe -or $HashSet.HasProtected -or $HashSet.AnyRecent) {
        $script:ProtectedCount++
        return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
    }
    if (-not (Test-PathStrictlyInside -CandidatePath $DepsDir -ParentPath $RootFull)) {
        $script:ProtectedCount++
        return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
    }

    if (-not $isWindowsHost) {
        if (Test-PathChainHasReparsePoint -Path $DepsDir) {
            $script:SkippedCount++
            return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
        }
        $allFiles = @($HashSet.Primaries) + @($HashSet.Sidecars)
        foreach ($entry in $allFiles) {
            if (-not (Test-Path -LiteralPath $entry.Path -PathType Leaf)) { continue }
            if (Test-PathChainHasReparsePoint -Path $entry.Path) { $script:SkippedCount++; return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false } }
            if (Test-IsProtectedFilePath -FilePath $entry.Path -RootFull $RootFull) { $script:ProtectedCount++; return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false } }
            try {
                $fi = [System.IO.FileInfo]::new($entry.Path)
                if ($fi.LastWriteTimeUtc -ge $CutoffUtc -or ($null -ne $AgeCutoffUtc -and $fi.LastWriteTimeUtc -ge $AgeCutoffUtc)) {
                    $script:ProtectedCount++
                    return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
                }
            } catch {
                $script:SkippedCount++
                return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
            }
        }
        $reclaimed = [int64]0
        foreach ($entry in $allFiles) {
            $lbl = if ($HashSet.Primaries -contains $entry) { $PrimaryLabel } else { $SidecarLabel }
            $reclaimed += Remove-FileSafely -FilePath $entry.Path -AllowedSubroot $DepsDir -ActionLabel $lbl -RootFull $RootFull -PreservePaths $PreservePaths
        }
        return [pscustomobject]@{ Bytes = $reclaimed; Evicted = $true }
    }

    # Pin ancestor chain from drive root down to $DepsDir before preflighting ANY hash-set member.
    $chain = $null
    $primaryHandles = [System.Collections.Generic.List[object]]::new()
    $sidecarHandles = [System.Collections.Generic.List[object]]::new()
    try {
        try {
            $chain = [Nioh3.Pruner.Win32Fs]::OpenPinnedChain($RootFull, $DepsDir)
        } catch {
            Write-Warning "Skipping deps hash-set $($HashSet.Crate)-$($HashSet.Hash) due to unstable/redirected deps chain: $($_.Exception.Message)"
            $script:SkippedCount++
            return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
        }

        $totalSize = [int64]0
        $allSpecs = [System.Collections.Generic.List[object]]::new()
        foreach ($p in $HashSet.Primaries) {
            $allSpecs.Add([pscustomobject]@{ Entry = $p; IsPrimary = $true; Label = $PrimaryLabel })
        }
        foreach ($s in $HashSet.Sidecars) {
            $allSpecs.Add([pscustomobject]@{ Entry = $s; IsPrimary = $false; Label = $SidecarLabel })
        }

        # Phase 1: Preflight-open EVERY member (primaries AND sidecars) with DELETE access (exclusive share)
        # and FILE_FLAG_OPEN_REPARSE_POINT. If ANY member fails, close all handles and delete ZERO files.
        foreach ($spec in $allSpecs) {
            $entry = $spec.Entry
            $normPath = Get-NormalizedFullPath -Path $entry.Path
            if (-not (Test-PathStrictlyInside -CandidatePath $normPath -ParentPath $DepsDir)) {
                $script:ProtectedCount++
                return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
            }
            if ($null -ne $PreservePaths -and $PreservePaths.Contains($normPath)) {
                $script:ProtectedCount++
                return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
            }
            if (Test-IsProtectedFilePath -FilePath $normPath -RootFull $RootFull) {
                $script:ProtectedCount++
                return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
            }

            $openRes = [Nioh3.Pruner.Win32Fs]::OpenFileForDelete($chain, $normPath, $chain.CanonicalContainer, [bool]$WhatIfPreference)
            if ($openRes.Status -eq 'Missing') {
                $openRes.Dispose()
                continue
            }
            if ($openRes.Status -ne 'Ok') {
                Write-Warning "Atomic preflight failed for $($HashSet.Crate)-$($HashSet.Hash) member $($entry.Name) ($($openRes.Status)); preserving entire hash-set."
                $openRes.Dispose()
                $script:SkippedCount++
                return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
            }
            if ($openRes.LastWriteTimeUtc -ge $CutoffUtc -or
                ($null -ne $AgeCutoffUtc -and $openRes.LastWriteTimeUtc -ge $AgeCutoffUtc)) {
                $openRes.Dispose()
                $script:ProtectedCount++
                return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
            }

            $totalSize += [int64]$openRes.Size
            if ($spec.IsPrimary) {
                $primaryHandles.Add($openRes)
            } else {
                $sidecarHandles.Add($openRes)
            }
        }

        if ($primaryHandles.Count -eq 0 -and $sidecarHandles.Count -eq 0) {
            return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
        }

        if (-not $PSCmdlet.ShouldProcess((Join-Path $DepsDir "$($HashSet.Crate)-$($HashSet.Hash).*"), $PrimaryLabel)) {
            if ($WhatIfPreference) {
                return [pscustomobject]@{ Bytes = $totalSize; Evicted = $true }
            }
            $script:SkippedCount++
            return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false }
        }

        # Phase 2: Mark all primaries then all sidecars for delete-on-close while every handle remains open.
        # If ANY mark fails, roll back ALL previously marked handles and check every undo result.
        $allHandles = @($primaryHandles) + @($sidecarHandles)
        $markRes = Invoke-AtomicHandleMark -Handles $allHandles
        if (-not $markRes.Succeeded) {
            if ($markRes.RollbackFailed) {
                $stillMarkedBytes = [int64]0
                foreach ($h in $allHandles) {
                    if ($h.DeleteMarked) {
                        $stillMarkedBytes += [int64]$h.Size
                    }
                }
                Add-RollbackErrors -Errors $markRes.Errors -Context "deps:$($HashSet.Crate)-$($HashSet.Hash)"
                $script:SkippedCount++
                return [pscustomobject]@{
                    Bytes          = $stillMarkedBytes
                    Evicted        = $false
                    RollbackFailed = $true
                    Errors         = @($markRes.Errors)
                }
            }
            $markErr = if ($markRes.Errors.Count -gt 0) { $markRes.Errors[0].win32Error } else { 0 }
            Write-Warning "Atomic delete-mark failed for $($HashSet.Crate)-$($HashSet.Hash) (win32=$markErr); rolled back entire hash-set."
            $script:SkippedCount++
            return [pscustomobject]@{ Bytes = [int64]0; Evicted = $false; RollbackFailed = $false; Errors = @($markRes.Errors) }
        }

        return [pscustomobject]@{ Bytes = $totalSize; Evicted = $true; RollbackFailed = $false; Errors = @() }
    } finally {
        foreach ($h in $sidecarHandles) {
            if ($null -ne $h) { try { $h.Dispose() } catch {} }
        }
        foreach ($h in $primaryHandles) {
            if ($null -ne $h) { try { $h.Dispose() } catch {} }
        }
        if ($null -ne $chain) {
            try { $chain.Dispose() } catch {}
        }
    }
}

function Get-CurrentBudgetState {
    param(
        [string]$RootFull,
        [int64]$BeforeCacheBytes,
        [int64]$BeforeFreeBytes,
        [int64]$ReclaimedBytes,
        [bool]$IsWhatIf
    )
    $estCache = [math]::Max([int64]0, $BeforeCacheBytes - $ReclaimedBytes)
    $estFree = if ($IsWhatIf) {
        $BeforeFreeBytes + $ReclaimedBytes
    } else {
        Get-VolumeFreeBytes -RootFull $RootFull
    }
    return [pscustomobject]@{
        CacheBytes = $estCache
        FreeBytes  = $estFree
    }
}

function Test-WithinBudget {
    param(
        [pscustomobject]$State,
        [int64]$MaxCacheBytes,
        [int64]$MinFreeBytes
    )
    return ($State.CacheBytes -le $MaxCacheBytes) -and ($State.FreeBytes -ge $MinFreeBytes)
}

function Add-StageResult {
    param(
        [string]$StageName,
        [int64]$BytesReclaimed,
        [int]$ItemsRemoved,
        [bool]$SkippedBecauseWithinBudget = $false
    )
    $script:StageResults.Add([pscustomobject]@{
        stage                      = $StageName
        reclaimedBytes             = $BytesReclaimed
        reclaimedMiB               = [math]::Round($BytesReclaimed / 1MB, 2)
        itemsRemoved               = $ItemsRemoved
        skippedBecauseWithinBudget = $SkippedBecauseWithinBudget
    })
}

# --- Main ---

if (-not (Test-Path -LiteralPath $BuildRoot -PathType Container)) {
    $emptySummary = [pscustomobject]@{
        buildRoot       = $BuildRoot
        whatIf          = [bool]$WhatIfPreference
        aggressive      = [bool]$Aggressive
        maxCacheGiB     = $MaxCacheGiB
        minFreeGiB      = $MinFreeGiB
        maxAgeDays      = $MaxAgeDays
        minTempAgeHours = $MinTempAgeHours
        beforeFreeGiB   = 0
        afterFreeGiB    = 0
        beforeCacheGiB  = 0
        afterCacheGiB   = 0
        reclaimedBytes  = 0
        reclaimedGiB    = 0
        skippedCount    = 0
        protectedCount  = 0
        rollbackFailed  = $false
        rollbackErrors  = @()
        stages          = @()
    }
    if ($Json) {
        Write-Output ($emptySummary | ConvertTo-Json -Depth 5)
    } elseif (-not $Quiet) {
        Write-Host "Build root does not exist: $BuildRoot (nothing to prune)."
    }
    exit 0
}

$buildRootFull = Get-NormalizedFullPath -Path $BuildRoot
if (Test-PathChainHasReparsePoint -Path $buildRootFull) {
    throw "Refusing to prune a BuildRoot with a reparse point or unreadable ancestor in its path chain: $buildRootFull"
}

$maxCacheBytes = [int64][math]::Floor($MaxCacheGiB * 1GB)
$minFreeBytes = [int64][math]::Ceiling($MinFreeGiB * 1GB)

$tmpRoot = Join-Path $buildRootFull 'tmp'
$buildCacheRoot = Join-Path $buildRootFull 'build-cache'
$rustTempRoot = Join-Path $buildCacheRoot 'rust-temp'
$toolsRoot = Join-Path $buildRootFull 'tools'
$tlaRoot = Join-Path $toolsRoot 'tla'

$beforeFreeBytes = Get-VolumeFreeBytes -RootFull $buildRootFull
$beforeCacheBytes = Get-TrackedCacheBytes -RootFull $buildRootFull

$stoppedEarly = $false

# Stage 1: Leaked temp trees in tmp\ and build-cache\rust-temp\
$state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
    $stoppedEarly = $true
    Add-StageResult -StageName 'stage1_leaked_temp' -BytesReclaimed 0 -ItemsRemoved 0 -SkippedBecauseWithinBudget $true
} else {
    $stageBytes = [int64]0
    $stageItems = 0
    $candidates = [System.Collections.Generic.List[object]]::new()

    if ((Test-Path -LiteralPath $tmpRoot -PathType Container) -and -not (Test-PathChainHasReparsePoint -Path $tmpRoot)) {
        try {
            foreach ($dir in [System.IO.Directory]::EnumerateDirectories($tmpRoot)) {
                $name = [System.IO.Path]::GetFileName($dir)
                if ($name -notmatch $leakedTempPrefixPattern) {
                    continue
                }
                if ((Get-ReparsePointStatus -Path $dir) -ne 'Normal') {
                    $script:SkippedCount++
                    continue
                }
                if (Test-TreeProtected -DirPath $dir -CutoffUtc $tempCutoffUtc -RootFull $buildRootFull -CheckProtectedTempName -AllowNestedReparse) {
                    $script:ProtectedCount++
                    continue
                }
                try {
                    $di = [System.IO.DirectoryInfo]::new($dir)
                    $candidates.Add([pscustomobject]@{
                        Path      = $dir
                        Subroot   = $tmpRoot
                        LastWrite = $di.LastWriteTimeUtc
                        Label     = 'Remove leaked temp directory'
                    })
                } catch {
                    $script:SkippedCount++
                }
            }
        } catch {
            Write-Warning "Cannot enumerate tmp root: $tmpRoot ($($_.Exception.Message))"
            $script:SkippedCount++
        }
    }

    if ((Test-Path -LiteralPath $rustTempRoot -PathType Container) -and -not (Test-PathChainHasReparsePoint -Path $rustTempRoot)) {
        try {
            foreach ($dir in [System.IO.Directory]::EnumerateDirectories($rustTempRoot)) {
                $name = [System.IO.Path]::GetFileName($dir)
                if ($name -notmatch '^nioh3-') {
                    continue
                }
                if ((Get-ReparsePointStatus -Path $dir) -ne 'Normal') {
                    $script:SkippedCount++
                    continue
                }
                if (Test-TreeProtected -DirPath $dir -CutoffUtc $tempCutoffUtc -RootFull $buildRootFull -AllowNestedReparse) {
                    $script:ProtectedCount++
                    continue
                }
                try {
                    $di = [System.IO.DirectoryInfo]::new($dir)
                    $candidates.Add([pscustomobject]@{
                        Path      = $dir
                        Subroot   = $rustTempRoot
                        LastWrite = $di.LastWriteTimeUtc
                        Label     = 'Remove leaked rust-temp directory'
                    })
                } catch {
                    $script:SkippedCount++
                }
            }
        } catch {
            Write-Warning "Cannot enumerate rust-temp root: $rustTempRoot ($($_.Exception.Message))"
            $script:SkippedCount++
        }
    }

    foreach ($cand in ($candidates | Sort-Object LastWrite, Path)) {
        $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
        if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
            $stoppedEarly = $true
            break
        }
        # Revalidate immediately before deleting.
        if (Test-TreeProtected -DirPath $cand.Path -CutoffUtc $tempCutoffUtc -RootFull $buildRootFull -CheckProtectedTempName -AllowNestedReparse) {
            $script:ProtectedCount++
            continue
        }
        $bytes = Remove-DirectorySafely -DirPath $cand.Path -AllowedSubroot $cand.Subroot -ActionLabel $cand.Label -RootFull $buildRootFull
        if ($bytes -gt 0 -or -not (Test-Path -LiteralPath $cand.Path)) {
            $stageBytes += $bytes
            $script:ReclaimedTotalBytes += $bytes
            $stageItems++
        }
        if ($script:RollbackFailed) {
            $stoppedEarly = $true
            break
        }
    }
    Add-StageResult -StageName 'stage1_leaked_temp' -BytesReclaimed $stageBytes -ItemsRemoved $stageItems
}

# Stage 2: Leaked TLC dirs in tools\tla\check-<32hex>
$state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
if ($stoppedEarly -or (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes)) {
    $stoppedEarly = $true
    Add-StageResult -StageName 'stage2_tla_check_dirs' -BytesReclaimed 0 -ItemsRemoved 0 -SkippedBecauseWithinBudget $true
} else {
    $stageBytes = [int64]0
    $stageItems = 0
    $tlaCandidates = [System.Collections.Generic.List[object]]::new()

    if ((Test-Path -LiteralPath $tlaRoot -PathType Container) -and -not (Test-PathChainHasReparsePoint -Path $tlaRoot)) {
        try {
            foreach ($dir in [System.IO.Directory]::EnumerateDirectories($tlaRoot)) {
                $name = [System.IO.Path]::GetFileName($dir)
                if ($name -notmatch $tlcCheckDirPattern) {
                    continue
                }
                if ((Get-ReparsePointStatus -Path $dir) -ne 'Normal') {
                    $script:SkippedCount++
                    continue
                }
                if (Test-TreeProtected -DirPath $dir -CutoffUtc $tempCutoffUtc -RootFull $buildRootFull) {
                    $script:ProtectedCount++
                    continue
                }
                try {
                    $di = [System.IO.DirectoryInfo]::new($dir)
                    $tlaCandidates.Add([pscustomobject]@{
                        Path      = $dir
                        LastWrite = $di.LastWriteTimeUtc
                    })
                } catch {
                    $script:SkippedCount++
                }
            }
        } catch {
            Write-Warning "Cannot enumerate TLA root: $tlaRoot ($($_.Exception.Message))"
            $script:SkippedCount++
        }
    }

    foreach ($cand in ($tlaCandidates | Sort-Object LastWrite, Path)) {
        $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
        if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
            $stoppedEarly = $true
            break
        }
        if (Test-TreeProtected -DirPath $cand.Path -CutoffUtc $tempCutoffUtc -RootFull $buildRootFull) {
            $script:ProtectedCount++
            continue
        }
        $bytes = Remove-DirectorySafely -DirPath $cand.Path -AllowedSubroot $tlaRoot -ActionLabel 'Remove leaked TLC check directory' -RootFull $buildRootFull
        if ($bytes -gt 0 -or -not (Test-Path -LiteralPath $cand.Path)) {
            $stageBytes += $bytes
            $script:ReclaimedTotalBytes += $bytes
            $stageItems++
        }
        if ($script:RollbackFailed) {
            $stoppedEarly = $true
            break
        }
    }
    Add-StageResult -StageName 'stage2_tla_check_dirs' -BytesReclaimed $stageBytes -ItemsRemoved $stageItems
}

# Stage 3: Disposable isolated Cargo targets in build-cache\ or build-cache\tauri-target\
$state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
if ($stoppedEarly -or (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes)) {
    $stoppedEarly = $true
    Add-StageResult -StageName 'stage3_isolated_targets' -BytesReclaimed 0 -ItemsRemoved 0 -SkippedBecauseWithinBudget $true
} else {
    $stageBytes = [int64]0
    $stageItems = 0
    $targetCandidates = [System.Collections.Generic.List[object]]::new()
    $tauriTargetRoot = Join-Path $buildCacheRoot 'tauri-target'

    foreach ($scanRoot in @($buildCacheRoot, $tauriTargetRoot)) {
        if (-not (Test-Path -LiteralPath $scanRoot -PathType Container)) { continue }
        if (Test-PathChainHasReparsePoint -Path $scanRoot) {
            Write-Warning "Skipping reparse-point scan root in Stage 3: $scanRoot"
            $script:SkippedCount++
            continue
        }
        try {
            foreach ($dir in [System.IO.Directory]::EnumerateDirectories($scanRoot)) {
                if (-not (Test-IsDisposableTargetCandidate -DirPath $dir)) { continue }
                if ((Get-ReparsePointStatus -Path $dir) -ne 'Normal') {
                    $script:SkippedCount++
                    continue
                }
                try {
                    $di = [System.IO.DirectoryInfo]::new($dir)
                    $targetCandidates.Add([pscustomobject]@{
                        Path      = $dir
                        ScanRoot  = $scanRoot
                        LastWrite = $di.LastWriteTimeUtc
                    })
                } catch {
                    $script:SkippedCount++
                }
            }
        } catch {
            Write-Warning "Cannot enumerate Stage 3 root: $scanRoot ($($_.Exception.Message))"
            $script:SkippedCount++
        }
    }

    foreach ($cand in ($targetCandidates | Sort-Object LastWrite, Path)) {
        $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
        if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
            $stoppedEarly = $true
            break
        }

        $lockCtx = Enter-CargoTargetLock -TargetDir $cand.Path -RootFull $buildRootFull -CreateMissingLocks -AllowDeleteOnLock -IsWhatIf ([bool]$WhatIfPreference)
        if ($null -eq $lockCtx) {
            Write-Warning "Skipping locked or redirected disposable Cargo target: $($cand.Path)"
            $script:SkippedCount++
            continue
        }

        $bytes = [int64]0
        $eligibleForCleanup = $false
        $locksMarkedForDelete = $false
        $knownDirsToTry = @()
        try {
            $procStatus = Get-ActiveProcessStatus
            $block = Test-ProcessBlocksTarget -ProcessStatus $procStatus -TargetDir $cand.Path
            if ($block.Blocked) {
                Write-Warning "Skipping disposable Cargo target ($($block.Reason)): $($cand.Path)"
                $script:SkippedCount++
                continue
            }
            # Re-verify disposable target eligibility (strict name/marker) AND fail-closed descendant
            # protection scan UNDER the acquired target/profile exclusion locks.
            if (-not (Test-IsDisposableTargetCandidate -DirPath $cand.Path)) {
                Write-Warning "Skipping disposable Cargo target after in-lock eligibility recheck failed: $($cand.Path)"
                $script:ProtectedCount++
                continue
            }
            if (Test-TreeProtected -DirPath $cand.Path -CutoffUtc $tempCutoffUtc -RootFull $buildRootFull -IgnoreFileMtimePaths $lockCtx.CreatedLockPaths -IgnoreDirMtimePaths $lockCtx.CreatedLockDirs) {
                $script:ProtectedCount++
                continue
            }
            # Pre-traversal snapshot guard: ensure no custom or newly appearing profile directory
            # exists outside CoveredProfileDirs before mutating ANY sibling inside the target.
            $liveProfileDirs = Get-CargoTargetProfileDirs -TargetDir $cand.Path
            if ($null -eq $liveProfileDirs) {
                Write-Warning "Skipping disposable Cargo target due to unreadable or redirected profile layout: $($cand.Path)"
                $script:SkippedCount++
                continue
            }
            $uncoveredProfile = $null
            foreach ($lp in $liveProfileDirs) {
                if (-not $lockCtx.CoveredProfileDirs.Contains($lp)) {
                    $uncoveredProfile = $lp
                    break
                }
            }
            if ($null -ne $uncoveredProfile) {
                Write-Warning "Skipping disposable Cargo target due to uncovered or newly appearing profile directory: $uncoveredProfile"
                $script:SkippedCount++
                continue
            }
            $eligibleForCleanup = $true
            $knownDirsToTry = @($lockCtx.LockDirs | Sort-Object { $_.Length } -Descending)
            [bool]$allRemoved = $false
            $bytes = Remove-DirectorySafely -DirPath $cand.Path -AllowedSubroot $cand.ScanRoot -ActionLabel 'Remove disposable isolated Cargo target' -RootFull $buildRootFull -PreservePaths $lockCtx.LockPaths -DeferredPinnedDirs $lockCtx.LockDirs -CoveredProfileDirs $lockCtx.CoveredProfileDirs -AllRemoved ([ref]$allRemoved)
            if ($script:RollbackFailed) {
                $stoppedEarly = $true
            } elseif ($allRemoved -and -not $WhatIfPreference -and $lockCtx.Handles.Count -gt 0) {
                $lockMarkRes = Set-CargoLockDeleteOnClose -LockContext $lockCtx
                if ($lockMarkRes.RollbackFailed) {
                    Add-RollbackErrors -Errors $lockMarkRes.Errors -Context "stage3-lock:$($cand.Path)"
                    $stoppedEarly = $true
                    $locksMarkedForDelete = $false
                } elseif (-not $lockMarkRes.Succeeded) {
                    if ($lockMarkRes.Errors.Count -gt 0) {
                        $err0 = $lockMarkRes.Errors[0]
                        Write-Warning "Skipping Stage 3 lock delete-on-close for $($cand.Path): $($err0.path) (win32=$($err0.win32Error)); rolled back cleanly."
                    }
                    $script:SkippedCount++
                    $locksMarkedForDelete = $false
                } else {
                    $locksMarkedForDelete = $true
                }
            }
        } finally {
            Exit-CargoTargetLock -LockContext $lockCtx
        }

        # After closing delete-on-close lock handles and releasing all pinned directory handles,
        # run the bounded bottom-up empty-dir teardown pass on the deferred target/profile dirs.
        if ($eligibleForCleanup -and $locksMarkedForDelete -and -not $script:RollbackFailed -and -not $WhatIfPreference -and $knownDirsToTry.Count -gt 0) {
            if ($isWindowsHost) {
                $canonicalScanRoot = [Nioh3.Pruner.Win32Fs]::GetCanonicalDirectoryIfNormal($cand.ScanRoot)
                if (-not [string]::IsNullOrEmpty($canonicalScanRoot)) {
                    foreach ($emptyDir in $knownDirsToTry) {
                        $delRes = [Nioh3.Pruner.Win32Fs]::DeleteEmptyDirectory($buildRootFull, $emptyDir, $canonicalScanRoot, $false)
                        if ($delRes.RollbackFailed) {
                            Add-RollbackErrors -Errors @([pscustomobject]@{
                                path       = $emptyDir
                                operation  = 'RestoreDirReadOnlyAttribute'
                                win32Error = [int]$delRes.RollbackWin32Error
                                message    = [string]$delRes.Message
                            }) -Context "stage3-dir:$emptyDir"
                            $stoppedEarly = $true
                            break
                        }
                        if ($delRes.Status -ne 'Deleted' -and $delRes.Status -ne 'Missing') {
                            if ($delRes.Status -ne 'NotEmpty') {
                                Write-Warning "Skipping disposable target empty-dir teardown ($($delRes.Status)): $emptyDir ($($delRes.Message))"
                                $script:SkippedCount++
                            }
                            break
                        }
                    }
                }
            } else {
                foreach ($emptyDir in $knownDirsToTry) {
                    if ((Test-Path -LiteralPath $emptyDir -PathType Container) -and -not (Test-PathChainHasReparsePoint -Path $emptyDir)) {
                        try {
                            if (-not [System.Linq.Enumerable]::Any([System.IO.Directory]::EnumerateFileSystemEntries($emptyDir))) {
                                [System.IO.Directory]::Delete($emptyDir, $false)
                            } else {
                                break
                            }
                        } catch {
                            break
                        }
                    }
                }
            }
        }

        if ($eligibleForCleanup -and ($bytes -gt 0 -or -not (Test-Path -LiteralPath $cand.Path))) {
            $stageBytes += $bytes
            $script:ReclaimedTotalBytes += $bytes
            $stageItems++
        }
        if ($script:RollbackFailed) {
            $stoppedEarly = $true
            break
        }
    }
    Add-StageResult -StageName 'stage3_isolated_targets' -BytesReclaimed $stageBytes -ItemsRemoved $stageItems
}

# Collect active primary Cargo target dirs with positive Cargo ownership for Stages 4-6.
$cargoTargets = [System.Collections.Generic.List[string]]::new()
if ((Test-Path -LiteralPath $buildCacheRoot -PathType Container) -and -not (Test-PathChainHasReparsePoint -Path $buildCacheRoot)) {
    try {
        foreach ($dir in [System.IO.Directory]::EnumerateDirectories($buildCacheRoot)) {
            $name = [System.IO.Path]::GetFileName($dir)
            if ($name -eq 'rust-temp') { continue }
            if ((Get-ReparsePointStatus -Path $dir) -ne 'Normal') { continue }
            if (Test-IsDisposableTargetCandidate -DirPath $dir) { continue }
            if (-not (Test-HasPositiveCargoOwnership -DirPath $dir)) { continue }
            if ((Test-Path -LiteralPath (Join-Path $dir 'debug') -PathType Container) -or
                (Test-Path -LiteralPath (Join-Path $dir 'release') -PathType Container)) {
                $cargoTargets.Add($dir)
            }
        }
    } catch {
        Write-Warning "Cannot enumerate Cargo targets in build-cache: $($_.Exception.Message)"
        $script:SkippedCount++
    }
}

# Stage 4: Cargo incremental\* pruning (per-target lock held throughout mutation)
$state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
if ($stoppedEarly -or (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes)) {
    $stoppedEarly = $true
    Add-StageResult -StageName 'stage4_incremental' -BytesReclaimed 0 -ItemsRemoved 0 -SkippedBecauseWithinBudget $true
} else {
    $stageBytes = [int64]0
    $stageItems = 0

    foreach ($target in $cargoTargets) {
        if ($stoppedEarly) { break }
        $lockCtx = Enter-CargoTargetLock -TargetDir $target -RootFull $buildRootFull -CreateMissingLocks -IsWhatIf ([bool]$WhatIfPreference)
        if ($null -eq $lockCtx) {
            Write-Warning "Skipping locked or redirected Cargo target for incremental pruning: $target"
            $script:SkippedCount++
            continue
        }
        try {
            if (-not (Test-HasPositiveCargoOwnership -DirPath $target)) {
                $script:ProtectedCount++
                continue
            }
            $procStatus = Get-ActiveProcessStatus
            $block = Test-ProcessBlocksTarget -ProcessStatus $procStatus -TargetDir $target
            if ($block.Blocked) {
                Write-Warning "Skipping Cargo target for incremental pruning ($($block.Reason)): $target"
                $script:SkippedCount++
                continue
            }

            $incCandidates = [System.Collections.Generic.List[object]]::new()
            foreach ($profile in @('debug', 'release')) {
                $incDir = Join-Path (Join-Path $target $profile) 'incremental'
                if (-not (Test-Path -LiteralPath $incDir -PathType Container)) { continue }
                if (Test-PathChainHasReparsePoint -Path $incDir) { continue }
                try {
                    foreach ($session in [System.IO.Directory]::EnumerateDirectories($incDir)) {
                        if ((Get-ReparsePointStatus -Path $session) -ne 'Normal') {
                            $script:SkippedCount++
                            continue
                        }
                        if (Test-TreeProtected -DirPath $session -CutoffUtc $tempCutoffUtc -RootFull $buildRootFull) {
                            $script:ProtectedCount++
                            continue
                        }
                        try {
                            $di = [System.IO.DirectoryInfo]::new($session)
                            $isStale = $di.LastWriteTimeUtc -lt $ageCutoffUtc
                            $eligibleWhenOverBudget = $Aggressive -or ($di.LastWriteTimeUtc -lt $tempCutoffUtc)
                            if ($isStale -or $eligibleWhenOverBudget) {
                                $incCandidates.Add([pscustomobject]@{
                                    Path      = $session
                                    Subroot   = $incDir
                                    LastWrite = $di.LastWriteTimeUtc
                                    IsStale   = $isStale
                                })
                            } else {
                                $script:ProtectedCount++
                            }
                        } catch {
                            $script:SkippedCount++
                        }
                    }
                } catch {
                    Write-Warning "Cannot enumerate incremental dir: $incDir ($($_.Exception.Message))"
                    $script:SkippedCount++
                }
            }

            foreach ($cand in ($incCandidates | Sort-Object @{ Expression = 'IsStale'; Descending = $true }, LastWrite, Path)) {
                $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
                if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
                    $stoppedEarly = $true
                    break
                }
                if (Test-TreeProtected -DirPath $cand.Path -CutoffUtc $tempCutoffUtc -RootFull $buildRootFull) {
                    $script:ProtectedCount++
                    continue
                }
                $bytes = Remove-DirectorySafely -DirPath $cand.Path -AllowedSubroot $cand.Subroot -ActionLabel 'Remove Cargo incremental session' -RootFull $buildRootFull -PreservePaths $lockCtx.LockPaths
                if ($bytes -gt 0 -or -not (Test-Path -LiteralPath $cand.Path)) {
                    $stageBytes += $bytes
                    $script:ReclaimedTotalBytes += $bytes
                    $stageItems++
                }
                if ($script:RollbackFailed) {
                    $stoppedEarly = $true
                    break
                }
            }
        } finally {
            Exit-CargoTargetLock -LockContext $lockCtx
        }
    }
    Add-StageResult -StageName 'stage4_incremental' -BytesReclaimed $stageBytes -ItemsRemoved $stageItems
}

# Stage 5: Cargo deps\ superseded atomic (crate, hash) set deduplication (per-target lock held)
$state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
if ($stoppedEarly -or (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes)) {
    $stoppedEarly = $true
    Add-StageResult -StageName 'stage5_deps_dedup' -BytesReclaimed 0 -ItemsRemoved 0 -SkippedBecauseWithinBudget $true
} else {
    $stageBytes = [int64]0
    $stageItems = 0

    foreach ($target in $cargoTargets) {
        if ($stoppedEarly) { break }
        $lockCtx = Enter-CargoTargetLock -TargetDir $target -RootFull $buildRootFull -CreateMissingLocks -IsWhatIf ([bool]$WhatIfPreference)
        if ($null -eq $lockCtx) {
            Write-Warning "Skipping locked or redirected Cargo target for deps deduplication: $target"
            $script:SkippedCount++
            continue
        }
        try {
            if (-not (Test-HasPositiveCargoOwnership -DirPath $target)) {
                $script:ProtectedCount++
                continue
            }
            $procStatus = Get-ActiveProcessStatus
            $block = Test-ProcessBlocksTarget -ProcessStatus $procStatus -TargetDir $target
            if ($block.Blocked) {
                Write-Warning "Skipping Cargo target for deps deduplication ($($block.Reason)): $target"
                $script:SkippedCount++
                continue
            }

            $evictQueue = [System.Collections.Generic.List[object]]::new()
            foreach ($profile in @('debug', 'release')) {
                $depsDir = Join-Path (Join-Path $target $profile) 'deps'
                if (-not (Test-Path -LiteralPath $depsDir -PathType Container)) { continue }
                if (Test-PathChainHasReparsePoint -Path $depsDir) { continue }

                $setsByKey = Get-DepsHashSets -DepsDir $depsDir -RootFull $buildRootFull -CutoffUtc $tempCutoffUtc
                if ($null -eq $setsByKey) {
                    $script:SkippedCount++
                    continue
                }

                # Group hash-sets that have at least one primary artifact by crate_stem.
                $setsByCrate = [System.Collections.Generic.Dictionary[string, System.Collections.Generic.List[object]]]::new($pathComparer)
                foreach ($setObj in $setsByKey.Values) {
                    if ($setObj.Primaries.Count -eq 0) {
                        continue
                    }
                    if (-not $setsByCrate.ContainsKey($setObj.Crate)) {
                        $setsByCrate[$setObj.Crate] = [System.Collections.Generic.List[object]]::new()
                    }
                    $setsByCrate[$setObj.Crate].Add($setObj)
                }

                foreach ($kvp in $setsByCrate.GetEnumerator()) {
                    $orderedSets = @($kvp.Value | Sort-Object @{ Expression = 'MaxLastWrite'; Descending = $true }, @{ Expression = 'Hash'; Descending = $true })
                    if ($orderedSets.Count -le 1) {
                        continue
                    }
                    # A newer hash-set may supersede an older set ONLY if the newer set covers a
                    # superset of the older set's primary artifact extensions (e.g., a metadata-only
                    # {.rmeta} set must NEVER evict an older {.rlib, .rmeta} set).
                    $keptSets = [System.Collections.Generic.List[object]]::new()
                    $keptSets.Add($orderedSets[0])
                    for ($i = 1; $i -lt $orderedSets.Count; $i++) {
                        $candidateSet = $orderedSets[$i]
                        $isSuperseded = $false
                        foreach ($kept in $keptSets) {
                            if ($kept.Unsafe) { continue }
                            if ($candidateSet.PrimaryExtensions.IsSubsetOf($kept.PrimaryExtensions)) {
                                $isSuperseded = $true
                                break
                            }
                        }
                        if (-not $isSuperseded) {
                            $keptSets.Add($candidateSet)
                            continue
                        }
                        if ($candidateSet.AnyRecent -or $candidateSet.Unsafe -or $candidateSet.HasProtected) {
                            $script:ProtectedCount++
                            $keptSets.Add($candidateSet)
                            continue
                        }
                        $evictQueue.Add([pscustomobject]@{
                            DepsDir = $depsDir
                            HashSet = $candidateSet
                        })
                    }
                }
            }

            foreach ($item in ($evictQueue | Sort-Object { $_.HashSet.MaxLastWrite }, { $_.HashSet.Crate }, { $_.HashSet.Hash })) {
                $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
                if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
                    $stoppedEarly = $true
                    break
                }
                $res = Remove-DepsHashSetAtomically -HashSet $item.HashSet -DepsDir $item.DepsDir -RootFull $buildRootFull -CutoffUtc $tempCutoffUtc -AgeCutoffUtc $null -PrimaryLabel 'Remove superseded Cargo deps artifact' -SidecarLabel 'Remove superseded Cargo deps sidecar' -PreservePaths $lockCtx.LockPaths
                if ($res.Bytes -gt 0 -or $res.Evicted) {
                    $stageBytes += $res.Bytes
                    $script:ReclaimedTotalBytes += $res.Bytes
                    if ($res.Evicted) {
                        $stageItems++
                    }
                }
                if ($res.RollbackFailed -or $script:RollbackFailed) {
                    $stoppedEarly = $true
                    break
                }
            }
        } finally {
            Exit-CargoTargetLock -LockContext $lockCtx
        }
    }
    Add-StageResult -StageName 'stage5_deps_dedup' -BytesReclaimed $stageBytes -ItemsRemoved $stageItems
}

# Stage 6: Age eviction (debug\examples\* then known hash-suffixed debug\deps\* sets older than MaxAgeDays; -Aggressive may remove debug\)
$state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
if ($stoppedEarly -or (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes)) {
    $stoppedEarly = $true
    Add-StageResult -StageName 'stage6_age_eviction' -BytesReclaimed 0 -ItemsRemoved 0 -SkippedBecauseWithinBudget $true
} else {
    $stageBytes = [int64]0
    $stageItems = 0

    foreach ($target in $cargoTargets) {
        if ($stoppedEarly) { break }
        $lockCtx = Enter-CargoTargetLock -TargetDir $target -RootFull $buildRootFull -CreateMissingLocks -IsWhatIf ([bool]$WhatIfPreference)
        if ($null -eq $lockCtx) {
            Write-Warning "Skipping locked or redirected Cargo target for stage 6 eviction: $target"
            $script:SkippedCount++
            continue
        }
        try {
            if (-not (Test-HasPositiveCargoOwnership -DirPath $target)) {
                $script:ProtectedCount++
                continue
            }
            $procStatus = Get-ActiveProcessStatus
            $block = Test-ProcessBlocksTarget -ProcessStatus $procStatus -TargetDir $target
            if ($block.Blocked) {
                Write-Warning "Skipping Cargo target for stage 6 eviction ($($block.Reason)): $target"
                $script:SkippedCount++
                continue
            }

            # 6a. debug\examples\* — ONLY generated build artifacts matching .(exe|pdb|d|exp|lib|ilk).
            $examplesDir = Join-Path (Join-Path $target 'debug') 'examples'
            if ((Test-Path -LiteralPath $examplesDir -PathType Container) -and -not (Test-PathChainHasReparsePoint -Path $examplesDir)) {
                $oldExamples = [System.Collections.Generic.List[object]]::new()
                try {
                    foreach ($file in [System.IO.Directory]::EnumerateFiles($examplesDir)) {
                        $name = [System.IO.Path]::GetFileName($file)
                        if ($name -notmatch $exampleArtifactPattern) {
                            $script:ProtectedCount++
                            continue
                        }
                        if ((Get-ReparsePointStatus -Path $file) -ne 'Normal') { continue }
                        if (Test-IsProtectedFilePath -FilePath $file -RootFull $buildRootFull) {
                            $script:ProtectedCount++
                            continue
                        }
                        try {
                            $fi = [System.IO.FileInfo]::new($file)
                            if ($fi.LastWriteTimeUtc -lt $ageCutoffUtc -and $fi.LastWriteTimeUtc -lt $tempCutoffUtc) {
                                $oldExamples.Add([pscustomobject]@{
                                    Path      = $file
                                    LastWrite = $fi.LastWriteTimeUtc
                                })
                            }
                        } catch {
                            $script:SkippedCount++
                        }
                    }
                } catch {
                    Write-Warning "Cannot enumerate debug\examples: $examplesDir ($($_.Exception.Message))"
                    $script:SkippedCount++
                }

                foreach ($f in ($oldExamples | Sort-Object LastWrite, Path)) {
                    $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
                    if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
                        $stoppedEarly = $true
                        break
                    }
                    $bytes = Remove-FileSafely -FilePath $f.Path -AllowedSubroot $examplesDir -ActionLabel 'Evict stale debug/examples artifact' -RootFull $buildRootFull -PreservePaths $lockCtx.LockPaths
                    if ($bytes -gt 0 -or -not (Test-Path -LiteralPath $f.Path)) {
                        $stageBytes += $bytes
                        $script:ReclaimedTotalBytes += $bytes
                        $stageItems++
                    }
                    if ($script:RollbackFailed) {
                        $stoppedEarly = $true
                        break
                    }
                }
            }
            if ($stoppedEarly) { break }

            # 6b. debug\deps\* — ONLY known hash-suffixed disposable outputs as atomic hash-sets.
            $debugDepsDir = Join-Path (Join-Path $target 'debug') 'deps'
            if ((Test-Path -LiteralPath $debugDepsDir -PathType Container) -and -not (Test-PathChainHasReparsePoint -Path $debugDepsDir)) {
                $setsByKey = Get-DepsHashSets -DepsDir $debugDepsDir -RootFull $buildRootFull -CutoffUtc $tempCutoffUtc -AgeCutoffUtc $ageCutoffUtc
                if ($null -eq $setsByKey) {
                    $script:SkippedCount++
                } else {
                    $evictSets = @($setsByKey.Values | Where-Object {
                        $_.AllOlderThanAge -and -not $_.AnyRecent -and -not $_.Unsafe -and -not $_.HasProtected
                    } | Sort-Object MaxLastWrite, Crate, Hash)

                    foreach ($setObj in $evictSets) {
                        $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
                        if (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes) {
                            $stoppedEarly = $true
                            break
                        }
                        $res = Remove-DepsHashSetAtomically -HashSet $setObj -DepsDir $debugDepsDir -RootFull $buildRootFull -CutoffUtc $tempCutoffUtc -AgeCutoffUtc $ageCutoffUtc -PrimaryLabel 'Evict stale debug/deps artifact' -SidecarLabel 'Evict stale debug/deps sidecar' -PreservePaths $lockCtx.LockPaths
                        if ($res.Bytes -gt 0 -or $res.Evicted) {
                            $stageBytes += $res.Bytes
                            $script:ReclaimedTotalBytes += $res.Bytes
                            if ($res.Evicted) {
                                $stageItems++
                            }
                        }
                        if ($res.RollbackFailed -or $script:RollbackFailed) {
                            $stoppedEarly = $true
                            break
                        }
                    }
                }
            }
            if ($stoppedEarly) { break }

            # 6c. -Aggressive: may remove debug\, still strictly fail-closed on protected files/recent descendants/reparse points.
            if ($Aggressive) {
                $state = Get-CurrentBudgetState -RootFull $buildRootFull -BeforeCacheBytes $beforeCacheBytes -BeforeFreeBytes $beforeFreeBytes -ReclaimedBytes $script:ReclaimedTotalBytes -IsWhatIf ([bool]$WhatIfPreference)
                if (-not (Test-WithinBudget -State $state -MaxCacheBytes $maxCacheBytes -MinFreeBytes $minFreeBytes)) {
                    $debugDir = Join-Path $target 'debug'
                    if ((Test-Path -LiteralPath $debugDir -PathType Container) -and -not (Test-PathChainHasReparsePoint -Path $debugDir)) {
                        if (Test-TreeProtected -DirPath $debugDir -CutoffUtc $tempCutoffUtc -RootFull $buildRootFull) {
                            $script:ProtectedCount++
                        } else {
                            $bytes = Remove-DirectorySafely -DirPath $debugDir -AllowedSubroot $target -ActionLabel 'Aggressive remove unlocked debug target' -RootFull $buildRootFull -PreservePaths $lockCtx.LockPaths
                            if ($bytes -gt 0 -or -not (Test-Path -LiteralPath $debugDir)) {
                                $stageBytes += $bytes
                                $script:ReclaimedTotalBytes += $bytes
                                $stageItems++
                            }
                            if ($script:RollbackFailed) {
                                $stoppedEarly = $true
                            }
                        }
                    }
                }
            }
        } finally {
            Exit-CargoTargetLock -LockContext $lockCtx
        }
    }
    Add-StageResult -StageName 'stage6_age_eviction' -BytesReclaimed $stageBytes -ItemsRemoved $stageItems
}

$afterFreeBytes = if ($WhatIfPreference) {
    $beforeFreeBytes + $script:ReclaimedTotalBytes
} else {
    Get-VolumeFreeBytes -RootFull $buildRootFull
}
$afterCacheBytes = if ($WhatIfPreference) {
    [math]::Max([int64]0, $beforeCacheBytes - $script:ReclaimedTotalBytes)
} else {
    Get-TrackedCacheBytes -RootFull $buildRootFull
}

$summary = [pscustomobject]@{
    buildRoot       = $buildRootFull
    whatIf          = [bool]$WhatIfPreference
    aggressive      = [bool]$Aggressive
    maxCacheGiB     = $MaxCacheGiB
    minFreeGiB      = $MinFreeGiB
    maxAgeDays      = $MaxAgeDays
    minTempAgeHours = $MinTempAgeHours
    beforeFreeGiB   = [math]::Round($beforeFreeBytes / 1GB, 3)
    afterFreeGiB    = [math]::Round($afterFreeBytes / 1GB, 3)
    beforeCacheGiB  = [math]::Round($beforeCacheBytes / 1GB, 3)
    afterCacheGiB   = [math]::Round($afterCacheBytes / 1GB, 3)
    reclaimedBytes  = $script:ReclaimedTotalBytes
    reclaimedGiB    = [math]::Round($script:ReclaimedTotalBytes / 1GB, 3)
    skippedCount    = $script:SkippedCount
    protectedCount  = $script:ProtectedCount
    rollbackFailed  = [bool]$script:RollbackFailed
    rollbackErrors  = @($script:RollbackErrors)
    stages          = @($script:StageResults)
}

if ($Json) {
    Write-Output ($summary | ConvertTo-Json -Depth 5)
} elseif (-not $Quiet) {
    $modeLabel = if ($WhatIfPreference) { 'DRY-RUN (WhatIf)' } else { 'APPLIED' }
    Write-Host "prune_build_cache [$modeLabel] root=$buildRootFull"
    Write-Host ("  Free GiB : {0:N3} -> {1:N3} (target >= {2:N2})" -f $summary.beforeFreeGiB, $summary.afterFreeGiB, $MinFreeGiB)
    Write-Host ("  Cache GiB: {0:N3} -> {1:N3} (target <= {2:N2})" -f $summary.beforeCacheGiB, $summary.afterCacheGiB, $MaxCacheGiB)
    Write-Host ("  Reclaimed: {0:N3} GiB ({1:N0} bytes) | skipped={2} | protected={3} | rollbackFailed={4}" -f $summary.reclaimedGiB, $summary.reclaimedBytes, $summary.skippedCount, $summary.protectedCount, $summary.rollbackFailed)
    foreach ($s in $summary.stages) {
        $note = if ($s.skippedBecauseWithinBudget) { ' (skipped: within budget)' } else { '' }
        Write-Host ("    - {0}: {1:N2} MiB ({2} items){3}" -f $s.stage, $s.reclaimedMiB, $s.itemsRemoved, $note)
    }
    foreach ($re in $summary.rollbackErrors) {
        Write-Host ("    ! rollback error [{0}] {1} ({2}, win32={3}): {4}" -f $re.context, $re.path, $re.operation, $re.win32Error, $re.message)
    }
}

if ($script:RollbackFailed) {
    exit 1
}
exit 0
