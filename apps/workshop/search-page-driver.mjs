/** Shared steps for browser checks that use the collapsed parts of the search page. */
async function open(page, part) {
  const toggle = page.locator(`.search-page .${part} > .disclosure-toggle`);
  if (await toggle.getAttribute('aria-expanded') !== 'true') await toggle.click();
}

/** The settings float and close on an outside click, so open them before each use. */
export const openSearchSettings = page => open(page, 'search-more');
export const openKnownId = page => open(page, 'known-id');

export async function fillSearchSetting(page, name, value) {
  await openSearchSettings(page);
  await page.locator('.search-more').getByRole('spinbutton', { name, exact: true }).fill(value);
}
