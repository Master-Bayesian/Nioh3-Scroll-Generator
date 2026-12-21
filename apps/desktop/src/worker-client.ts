import type { WorkerRequest } from '../../../packages/contracts/generated';

import type { Handshake } from '../../../packages/contracts/responses';

export type SearchHandshake = Handshake & {
  capabilities: Handshake['capabilities'] & { star_effect_filter?: boolean };
};

export type ScrollProfile = {
  revision?: 0 | 1 | 2;
  record_type?: number;
  calamity_extra?: boolean;
};
export type CatalogOptions = ScrollProfile & {playthrough?: 1 | 2 | 3 | 4 | 5};
export type InstalledFields = ScrollProfile & {mode_mask?: 1 | 2 | 4; installable?: boolean; masterpiece_grace_id?: number};
type BaseStart = Extract<WorkerRequest, { method: 'search.start' }>['params'];
export type StartParams = BaseStart & {query: BaseStart['query'] & ScrollProfile & {require_star_effect?: boolean; include_revision_prediction?: boolean; masterpiece_grace_ids?: number[]}};
