import {preview_routes} from './route-preview-core.mjs';
import {preview_rollout} from './rollout-preview.mjs';
import {plan_rollout} from '../../atto-fleet/src/plan-rollout.mjs';
export function preview_deployment_routes(previous,desired,workspace,seams,max_states=4096){return preview_routes(previous,desired,workspace,seams,preview_rollout,plan_rollout,max_states);}
