import type { CatalogOptions, InstalledFields } from './worker-client';
import type {JobSnapshot} from '../../../packages/contracts/responses';
import type {ProtectedResult} from './operations-api';
import type { VisualAddonInspection, VisualAddonRequest } from './visual-addon-api';
export type {
  DxgiStatus,
  HdrState,
  OtherAddon,
  VisualAddonHdrStatus,
  VisualAddonInspection,
  VisualAddonManifests,
  VisualAddonRequest,
  VisualAddonSettings,
} from './visual-addon-api';
export type CandidateView=JobSnapshot['candidates'][number] & InstalledFields;
export type GameFeatureSupport='supported'|'experimental'|'unsupported'|'unavailable';
export interface TelemetryStatus {
 enabled:boolean;
 disabledByEnv:boolean;
 lastSentDay:string|null;
 lastSentVersion:string|null;
}
export interface TelemetryApi {
 status():Promise<TelemetryStatus>;
 setEnabled(enabled:boolean):Promise<TelemetryStatus>;
 ping(params:{channel:'stable'|'beta';locale:'zh-CN'|'en-US'|'ja-JP';game_version:string}):Promise<{queued:boolean}>;
}
export interface GameInstallationInspection {
 executable:string|null;
 file_version:string|null;
 restart_required:boolean;
 source:'selected'|'automatic';
 identity_error:{code:string;message:string}|null;
 compatibility:{
  status:'known'|'mismatch'|'unknown'|'unavailable';
  version_mismatch?:boolean;
  expected_version?:string|null;
  display_version:string|null;
  data_version:string|null;
  resource_directory:string|null;
  runtime_profile:string|null;
  features:{offline_scroll_generation:GameFeatureSupport;character_read_edit:GameFeatureSupport;native_scroll_add:GameFeatureSupport;native_equipment_add:GameFeatureSupport};
  reason:string;
 };
}
export interface ReviewApi {
 favorites(params:{action:'list'|'add'|'remove';sample?:import('../../workshop/model').Sample;reference_id?:string;key?:string}):Promise<import('../../workshop/model').Sample[]>;
 update(params:import('./update-state').UpdateCommand):Promise<import('./update-state').UpdateState>;
 auxiliary(params:{seed:number;playthrough:number}):Promise<NonNullable<CandidateView['auxiliary']>&{initial_challenge_capacity:number}>;
 dataDirectory(action:'inspect'|'set'|'reset'|'open'):Promise<{data_directory:string;restart_required:boolean}|null>;
 gameInstallation(action:'inspect'|'select'|'reset'):Promise<GameInstallationInspection|null>;
 visualAddon(params:VisualAddonRequest):Promise<VisualAddonInspection|null>;
 openSaveFolder(params:{save_id:string;snapshot_id:string}):Promise<void>;
 log(message:string):Promise<void>;
 copyLog():Promise<void>;
 /** Write one feedback file (diagnostics and recent log) and show it in Explorer. */
 exportFeedback():Promise<{path:string}>;
 windowAction(action:'minimize'|'maximize'|'close'):Promise<void>;
 setCloseReview?(state:{dirty:boolean;locale:'zh-CN'|'en-US'|'ja-JP'}):Promise<void>;
 retain(params:{job_id:string;candidate_id:string;source?:'runtime'|'search'}):Promise<{reference_id:string}>;
 release(referenceId:string):Promise<void>;
 preview(params:CatalogOptions & {seed:number;rarity:3|4|5;level:number;retain?:boolean;forecast?:boolean;counter?:number;pity?:number;preservation_threshold?:number;reroll_slot?:number}):Promise<{candidate:CandidateView;forecast_record?:string;reference_id:string|null}>;
 prepareCart(params:{mode:'save'|'live';save_id:string;snapshot_id:string;references:string[];recommended_level:number;transfer_count:number}):Promise<ProtectedResult>;
 liveBatchHistory?(page:number):Promise<{claims:{batch_id:string;claimed_at:number}[];more:boolean}>;
 openBackupFolder():Promise<void>;
 openLink(name:'github'|'qq'|'updates'|'reshade'|'renodx'|'lilium'|'ruaavictor'|'kofi'):Promise<void>;
 copyText(text:string):Promise<void>;
 exportLoadout?(params:{content:string;filename?:string}):Promise<{saved:boolean;path?:string}>;
 revealExportedLoadout?():Promise<{revealed:boolean}>;
 telemetry?:TelemetryApi;
}
declare global {interface Window {review:ReviewApi}}
