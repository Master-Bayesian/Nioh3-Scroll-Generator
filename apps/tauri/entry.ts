import './bridge';
import { invoke } from '@tauri-apps/api/core';
if (!localStorage.getItem('nioh3-ui-locale')) {
  const locale = await window.preferences.getLocale();
  localStorage.setItem('nioh3-ui-locale', locale);
}
const pc30001 = await invoke<boolean>('desktop_request', {channel:'pc30001:available',value:null});
if (pc30001) {
  const {installPC30001,markUnavailable} = await import('./pc30001-data');
  type GameData = import('./pc30001-data').GameData;
  const read = (value: string) => invoke<GameData>('desktop_request', {channel:'pc30001:catalog',value});
  try {
    installPC30001(await read('zh-CN'), await read('en-US'), await read('ja-JP'));
    const {loadInstalledPools} = await import('../workshop/desktop-bridge');
    await loadInstalledPools();
  } catch (error) {
    markUnavailable(String(error) || 'PC30001_DATA_INCOMPLETE');
  }
}
await import('../workshop/main');
const ready = () => {
  if (!document.querySelector('#root .shell')) return false;
  // The host keeps an explicit retryable startup state for the Updates panel.
  requestAnimationFrame(() => requestAnimationFrame(() => void invoke('desktop_request', {channel:'support:ready',value:null}).catch(() => undefined)));
  return true;
};
if (!ready()) {
  const observer = new MutationObserver(() => { if (ready()) observer.disconnect(); });
  observer.observe(document.getElementById('root')!, {childList:true});
}
