import {prepare_global_preview} from './global-preview-core.mjs';
import {normalize_architecture,architecture_fingerprint} from '../../atto-arch/src/architecture.mjs';
import {verify_rollout} from '../../atto-fleet/src/rollout.mjs';
import {plan_application_explained} from '../../atto-fleet/src/application-explain.mjs';
import {classify_plan} from './plan.mjs';
export function preview_application_rollout(previous,desired,workspace,inventory,budget=4096){return prepare_global_preview(previous,desired,workspace,inventory,{normalize:normalize_architecture,fingerprint:architecture_fingerprint,classify:classify_plan,pair_check:verify_rollout,search:plan_application_explained},budget);}
