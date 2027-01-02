/** Set by the Nexus Mods build. Every other build leaves it undefined. */
declare const NIOH3_NEXUS_EDITION: boolean | undefined;

/**
 * The Nexus Mods edition never goes online and opens no web page: no updates, statistics,
 * add-on downloads, chat or tip links. `nexus-stubs.tsx` replaces the panels that need them,
 * and the host is compiled without its `online` feature.
 */
export const nexusEdition = typeof NIOH3_NEXUS_EDITION !== "undefined" && NIOH3_NEXUS_EDITION;
