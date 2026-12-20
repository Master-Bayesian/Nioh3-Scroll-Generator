/*
 * Copyright (C) 2023 Carlos Lopez
 * SDR adaptation by RUAAVICTOR and contributors.
 * SPDX-License-Identifier: MIT
 */

#include <include/reshade_api_resource.hpp>
#define ImTextureID ImU64

#include <array>
#include <bit>
#include <cmath>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <span>
#include <string>
#include <windows.h>

#include <deps/imgui/imgui.h>
#include <embed/shaders.h>
#include <embed/studio_preset.h>
#include <include/reshade.hpp>
#include <nlohmann/json.hpp>

namespace {
float* StudioInjectionSnapshot();
}

// The standalone build redirects RenoDX's constant-buffer reads to a
// thread-local snapshot. The default upstream path is preserved elsewhere.
#define RENODX_NIOH3_INJECTION_SNAPSHOT() StudioInjectionSnapshot()
#include "../../mods/shader.hpp"
#include "./shared.h"

namespace {

constexpr size_t WORD_COUNT = 22;
constexpr uint32_t VERSION = 1;
constexpr wchar_t MAPPING_NAME[] = L"Local\\Nioh3StudioRenoDxSdrV1";
constexpr wchar_t SETTINGS_NAME[] = L"renodx-nioh3-sdr-studio.json";
static_assert(sizeof(ShaderInjectData) == WORD_COUNT * sizeof(float));

struct LiveBlock {
  LONG sequence;
  LONG version;
  LONG pid;
  LONG start_low;
  LONG start_high;
  LONG checksum;
  LONG acknowledged;
  std::array<LONG, WORD_COUNT> words;
};
static_assert(sizeof(LiveBlock) == (7 + WORD_COUNT) * sizeof(LONG));

renodx::mods::shader::CustomShaders custom_shaders = {
    CustomShaderEntry(0xDA09ACE3), CustomShaderEntry(0x6DDCBB4C),
    CustomShaderEntry(0x84BB1EEF), CustomShaderEntry(0x7D8A20C5),
    CustomShaderEntry(0xD2B8CD28),
};

// RenoDX also takes the address to determine the constant-buffer size.
ShaderInjectData injection_layout{};
SRWLOCK snapshot_lock = SRWLOCK_INIT;
SRWLOCK present_lock = SRWLOCK_INIT;
using Words = std::array<uint32_t, WORD_COUNT>;
Words settings{};
Words frame{};
HANDLE mapping = nullptr;
LiveBlock* block = nullptr;
uint32_t generation = 0;
uint32_t retries = 0;
uint32_t noise = 0xb01dcafeu;
FILETIME process_start{};
bool initialized = false;

uint32_t Load(LONG& value) {
  return static_cast<uint32_t>(InterlockedCompareExchange(&value, 0, 0));
}

uint32_t Checksum(const Words& words) {
  uint32_t hash = 2166136261u;
  for (const auto word : words) hash = (hash ^ word) * 16777619u;
  return hash;
}

constexpr std::array<std::array<float, 2>, WORD_COUNT - 1> ranges = {{
    {0, 1}, {0, 1}, {0, 1}, {0, 1}, {0, 2}, {0.75f, 1.25f}, {0, 2},
    {0, 2}, {0, 2}, {0, 2}, {0, 2}, {0, 1}, {0, 1}, {0, 64},
    {0, 1}, {0, 1}, {0, 1}, {0, 1}, {0, 1}, {0, 1}, {0, 1},
}};

bool Valid(const Words& words) {
  if ((words[0] & ~0x1fbfu) != 0 || ((words[0] >> 10) & 7u) > 5) return false;
  for (size_t i = 0; i < ranges.size(); ++i) {
    const float value = std::bit_cast<float>(words[i + 1]);
    if (!(ranges[i][0] <= value && value <= ranges[i][1])) return false;
  }
  return true;
}

uint32_t UnsignedField(const nlohmann::json& value, uint32_t maximum) {
  if (!value.is_number_unsigned()) return maximum + 1;
  const auto number = value.get<uint64_t>();
  return number <= maximum ? static_cast<uint32_t>(number) : maximum + 1;
}

bool Parse(std::string_view json, Words& result) {
  size_t fields = 0;
  const auto count_fields = [&](int depth, nlohmann::json::parse_event_t event, nlohmann::json&) {
    if (depth == 1 && event == nlohmann::json::parse_event_t::key) ++fields;
    return true;
  };
  const auto value = nlohmann::json::parse(json, count_fields, false);
  // Require all six supported fields and reject duplicate keys.
  if (!value.is_object() || value.size() != 6 || fields != value.size()) return false;
  try {
    if (UnsignedField(value.at("version"), VERSION) != VERSION) return false;
    const auto& groups = value.at("groups");
    const auto& sliders = value.at("values");
    if (!groups.is_array() || groups.size() != 6
        || !sliders.is_array() || sliders.size() != ranges.size()) return false;
    const auto tone = UnsignedField(value.at("tone_map"), 5);
    const auto emissive = UnsignedField(value.at("emissive_red"), 3);
    if (tone > 5 || emissive > 3) return false;

    Words candidate{};
    for (size_t i = 0; i < groups.size(); ++i) {
      candidate[0] |= uint32_t(groups[i].get<bool>()) << i;
    }
    candidate[0] |= (uint32_t(value.at("perceptual_grain").get<bool>()) << 7)
                    | (emissive << 8) | (tone << 10);
    for (size_t i = 0; i < sliders.size(); ++i) {
      if (!sliders[i].is_number()) return false;
      const auto number = sliders[i].get<double>();
      if (!std::isfinite(number) || number < ranges[i][0] || number > ranges[i][1]) return false;
      candidate[i + 1] = std::bit_cast<uint32_t>(static_cast<float>(number));
    }
    if (!Valid(candidate)) return false;
    result = candidate;
    return true;
  } catch (const nlohmann::json::exception&) {
    return false;
  }
}

void Initialize() {
  if (initialized) return;
  initialized = true;
  Parse(STUDIO_PRESET_ONE, settings);
  std::wstring executable(32768, L'\0');
  const DWORD length = GetModuleFileNameW(nullptr, executable.data(), static_cast<DWORD>(executable.size()));
  if (length && length < executable.size()) {
    executable.resize(length);
    std::ifstream file(std::filesystem::path(executable).parent_path() / SETTINGS_NAME, std::ios::binary);
    std::array<char, 4097> bytes{};
    if (file) {
      file.read(bytes.data(), bytes.size());
      if (file.eof() && file.gcount() <= 4096) {
        Parse({bytes.data(), static_cast<size_t>(file.gcount())}, settings);
      }
    }
  }
  FILETIME exit{}, kernel{}, user{};
  GetProcessTimes(GetCurrentProcess(), &process_start, &exit, &kernel, &user);
  // Create the empty channel once so it is ready on the first Studio update.
  mapping = CreateFileMappingW(INVALID_HANDLE_VALUE, nullptr, PAGE_READWRITE, 0,
                               static_cast<DWORD>(sizeof(LiveBlock)), MAPPING_NAME);
  if (mapping) {
    block = static_cast<LiveBlock*>(MapViewOfFile(mapping, FILE_MAP_WRITE, 0, 0, sizeof(LiveBlock)));
    if (!block) {
      CloseHandle(mapping);
      mapping = nullptr;
    }
  }
  AcquireSRWLockExclusive(&snapshot_lock);
  frame = settings;
  ReleaseSRWLockExclusive(&snapshot_lock);
}

void OnInitDevice(reshade::api::device* device) {
  if (device->get_api() != reshade::api::device_api::d3d12) return;
  AcquireSRWLockExclusive(&present_lock);
  Initialize();
  ReleaseSRWLockExclusive(&present_lock);
}

uint32_t Refresh() {
  if (block == nullptr) {
    if (retries++ % 30 != 0) return 0;
    mapping = OpenFileMappingW(FILE_MAP_WRITE, FALSE, MAPPING_NAME);
    if (!mapping) return 0;
    block = static_cast<LiveBlock*>(MapViewOfFile(mapping, FILE_MAP_WRITE, 0, 0, sizeof(LiveBlock)));
    if (!block) {
      CloseHandle(mapping);
      mapping = nullptr;
      return 0;
    }
  }
  const auto sequence = Load(block->sequence);
  if (sequence == 0 || sequence == generation || (sequence & 1u)) return 0;
  if (Load(block->version) != VERSION || Load(block->pid) != GetCurrentProcessId()
      || Load(block->start_low) != process_start.dwLowDateTime
      || Load(block->start_high) != process_start.dwHighDateTime) return 0;
  Words words{};
  for (size_t i = 0; i < words.size(); ++i) words[i] = Load(block->words[i]);
  const auto checksum = Load(block->checksum);
  if (sequence != Load(block->sequence) || checksum != Checksum(words) || !Valid(words)) return 0;
  settings = words;
  generation = sequence;
  return sequence;
}

void OnPresent(reshade::api::command_queue*, reshade::api::swapchain* swapchain,
               const reshade::api::rect*, const reshade::api::rect*, uint32_t,
               const reshade::api::rect*) {
  if (swapchain->get_device()->get_api() != reshade::api::device_api::d3d12) return;
  AcquireSRWLockExclusive(&present_lock);
  Initialize();
  const auto applied = Refresh();
  // Preserve animated perceptual grain. Studio's random value is its phase.
  noise ^= noise << 13;
  noise ^= noise >> 17;
  noise ^= noise << 5;
  const float phase = std::bit_cast<float>(settings[18]);
  const auto random = std::fmod(phase + static_cast<float>(noise >> 8) / 16777216.f, 1.f);
  AcquireSRWLockExclusive(&snapshot_lock);
  frame = settings;
  frame[18] = std::bit_cast<uint32_t>(random);
  ReleaseSRWLockExclusive(&snapshot_lock);
  if (applied) InterlockedExchange(&block->acknowledged, static_cast<LONG>(applied));
  ReleaseSRWLockExclusive(&present_lock);
}

float* StudioInjectionSnapshot() {
  thread_local std::array<float, WORD_COUNT> snapshot;
  AcquireSRWLockShared(&snapshot_lock);
  std::memcpy(snapshot.data(), frame.data(), sizeof(frame));
  ReleaseSRWLockShared(&snapshot_lock);
  return snapshot.data();
}

bool Enabled(uint32_t mask) {
  AcquireSRWLockShared(&snapshot_lock);
  const bool enabled = (frame[0] & mask) != 0;
  ReleaseSRWLockShared(&snapshot_lock);
  return enabled;
}

}  // namespace

extern "C" __declspec(dllexport) constexpr const char* NAME = "RenoDX for Nioh 3 SDR";
extern "C" __declspec(dllexport) constexpr const char* DESCRIPTION = "Nioh 3 Studio native SDR controls";

BOOL APIENTRY DllMain(HMODULE module, DWORD reason, LPVOID) {
  if (reason == DLL_PROCESS_ATTACH) {
    if (!reshade::register_addon(module)) return FALSE;
    reshade::register_event<reshade::addon_event::init_device>(OnInitDevice);
    reshade::register_event<reshade::addon_event::present>(OnPresent);
    for (auto& [hash, shader] : custom_shaders) {
      // Keep the original draw path for disabled groups and Preset Off.
      const uint32_t mask = hash == 0xDA09ACE3 ? NIOH_BLOOM
                          : (hash == 0x6DDCBB4C || hash == 0x84BB1EEF) ? NIOH_POST
                          : NIOH_LUT | NIOH_TOE | NIOH_GRADE | NIOH_CHROMA | NIOH_BLOOM | NIOH_POST;
      shader.on_replace = [mask](reshade::api::command_list*) { return Enabled(mask); };
    }
    renodx::mods::shader::on_init_pipeline_layout = [](reshade::api::device* device, auto, auto) {
      return device->get_api() == reshade::api::device_api::d3d12;
    };
    renodx::mods::shader::expected_constant_buffer_space = 50;
    renodx::mods::shader::expected_constant_buffer_index = 13;
    renodx::mods::shader::allow_multiple_push_constants = true;
    renodx::mods::shader::Use(reason, custom_shaders, &injection_layout);
  } else if (reason == DLL_PROCESS_DETACH) {
    reshade::unregister_event<reshade::addon_event::present>(OnPresent);
    reshade::unregister_event<reshade::addon_event::init_device>(OnInitDevice);
    renodx::mods::shader::Use(reason, custom_shaders, &injection_layout);
    if (block) UnmapViewOfFile(block);
    if (mapping) CloseHandle(mapping);
    reshade::unregister_addon(module);
  }
  return TRUE;
}
