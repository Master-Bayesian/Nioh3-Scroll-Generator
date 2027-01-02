import { nexusEdition } from '../workshop/edition';
import { invoke } from '@tauri-apps/api/core';
import { createDiagnosticInvoker } from '../desktop/src/invoke-with-diagnostics';
const call = createDiagnosticInvoker((channel, value = null) => invoke('desktop_request', { channel, value })) as (channel: string, value?: unknown) => Promise<any>;
window.nioh = {
  handshake: () => call('core:handshake'), searchCatalog: (rarity, locale, options) => call('core:catalog', { rarity, locale, ...options }),
  resolveRecommendedLevel: v => call('core:recommended-level', v), checkFeasibility: q => call('core:feasibility', q), startSearch: p => call('core:start', p),
  currentSearch: () => call('core:current'), snapshot: id => call('core:snapshot', id), cancelSearch: id => call('core:cancel', id), restartWorker: () => call('core:restart'),
};
window.operations = {
  prepareCount: p => call('operations:prepare-count', p), prepareScrollEdit: p => call('operations:prepare-scroll-edit', p), selectSave: () => call('operations:select'), resignSave: p => call('operations:resign', p), execute: p => call('operations:execute', p),
  snapshot: (role, jobId) => call('operations:snapshot', {role, jobId}), cancel: (role, jobId) => call('operations:cancel', {role, jobId}), current: role => call('operations:current', role),
  prepareInstall: p => call('operations:install', p), prepareLiveAdd: p => call('operations:live-add', p), generate: p => call('operations:generate', p), searchNative: p => call('operations:native-search', p),
  captureGrace: p => call('operations:capture-grace', p), bindCachedSearch: p => call('operations:bind-cache', p),
};
window.preferences = { getLocale: () => call('preferences:locale'), setLocale: v => call('preferences:set-locale', v) };
window.support = { diagnostics: () => call('support:diagnostics'), exportDiagnostics: () => call('support:export'), resetTool: () => call('support:reset') };
window.review = {
  favorites: p => call('review:favorites', p), update: p => call('review:update', p), auxiliary: p => call('review:auxiliary', p), dataDirectory: p => call('review:data-directory', p),
  gameInstallation: p => call('review:game-installation', p),
  visualAddon: p => call('review:visual-addon', p),
  openSaveFolder: p => call('review:save-folder', p), log: p => call('review:log', p), copyLog: () => call('review:copy-log'), exportFeedback: () => call('review:feedback'),windowAction: p => call('review:window', p),
  setCloseReview: p => call('review:window', p),
  liveBatchHistory: page => call('review:live-batch-history', page),
  retain: p => call('review:retain', p), release: p => call('review:release', p), preview: p => call('review:preview', p), prepareCart: p => call('review:prepare-cart', p),
  openBackupFolder: () => call('review:backup-folder'), openLink: p => nexusEdition ? Promise.reject(new Error('NEXUS_EDITION_OFFLINE')) : call('review:link', p), copyText: p => call('review:copy', p),
  exportLoadout: p => call('review:export-loadout', p), revealExportedLoadout: () => call('review:reveal-exported-loadout'),
  telemetry: nexusEdition ? undefined : {
    status: () => call('telemetry:status'),
    setEnabled: enabled => call('telemetry:set-enabled', { enabled }),
    ping: p => call('telemetry:ping', p),
  },
};
document.addEventListener('mousedown', e => {
  if (e.button === 0 && (e.target as Element).closest('.topbar') && !(e.target as Element).closest('button,input,a,select')) void call('review:window', 'drag');
});
