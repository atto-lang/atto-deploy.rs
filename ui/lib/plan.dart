import 'dart:convert';

class PlanAction {
  final String id;
  final bool build, verify, migration, protocol, placement;
  final List<String> reasons;
  const PlanAction(this.id, this.build, this.verify, this.migration,
      this.protocol, this.placement, this.reasons);

  factory PlanAction.parse(Object? raw) {
    if (raw is! Map<String, dynamic>) throw const FormatException('Invalid action');
    final id = raw['id'];
    if (id is! String || id.isEmpty || id.length > 256) {
      throw const FormatException('Invalid component identity');
    }
    bool flag(String key) {
      final v = raw[key];
      if (v is! bool) throw FormatException('Missing boolean: $key');
      return v;
    }
    return PlanAction(id, flag('build'), flag('verify'),
        flag('review_migration'), flag('review_protocol'),
        flag('reconcile_placement'), strings(raw['reasons'], 64));
  }
}

List<String> strings(Object? raw, int limit) {
  if (raw is! List || raw.length > limit ||
      raw.any((v) => v is! String || v.isEmpty || v.length > 256)) {
    throw const FormatException('Invalid string inventory');
  }
  return List<String>.unmodifiable(raw.cast<String>());
}

class AdvisoryPlan {
  final List<PlanAction> actions;
  final List<String> retirements;
  final String graphEvidence;
  const AdvisoryPlan(this.actions, this.retirements, this.graphEvidence);

  factory AdvisoryPlan.parse(String text) {
    if (text.length > 1024 * 1024) throw const FormatException('Plan exceeds input budget');
    final raw = jsonDecode(text);
    if (raw is! Map<String, dynamic> ||
        raw['deployment_authorized'] != false ||
        raw['requires_verified_artifact_inventory'] != true) {
      throw const FormatException('Expected an explicitly non-authorizing advisory plan');
    }
    final evidence = raw['workspace_graph_evidence'];
    if (evidence != 'DECLARED_ONLY' && evidence != 'UNVERIFIED') {
      throw const FormatException('Unknown graph evidence');
    }
    final rows = raw['actions'];
    if (rows is! List || rows.length > 2000) throw const FormatException('Invalid action inventory');
    final actions = rows.map(PlanAction.parse).toList(growable: false);
    final ids = actions.map((a) => a.id).toSet();
    if (ids.length != actions.length) throw const FormatException('Duplicate component');
    final retirements = strings(raw['retirement_candidates'], 2000);
    if (retirements.toSet().length != retirements.length ||
        retirements.any(ids.contains)) {
      throw const FormatException('Conflicting retirement inventory');
    }
    return AdvisoryPlan(List.unmodifiable(actions), retirements, evidence as String);
  }
}
