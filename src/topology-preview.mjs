import {prepare_topology_preview} from './topology-preview-core.mjs';
import {normalize_architecture,architecture_fingerprint} from '../../atto-arch/src/architecture.mjs';
import {verify_rollout} from '../../atto-fleet/src/rollout.mjs';
import {plan_topology} from '../../atto-fleet/src/topology-plan.mjs';
import {classify_plan} from './plan.mjs';
export function preview_topology_rollout(previous,desired,workspace,inventory,budget=4096){return prepare_topology_preview(previous,desired,workspace,inventory,{normalize:normalize_architecture,fingerprint:architecture_fingerprint,classify:classify_plan,pair_check:verify_rollout,search:plan_topology},budget);}
