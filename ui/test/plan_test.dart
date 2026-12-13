import 'dart:convert';
import 'package:flutter_test/flutter_test.dart';
import 'package:atto_deploy_console/plan.dart';
import 'package:atto_deploy_console/main.dart';
import 'package:flutter/material.dart';

Map<String, dynamic> receipt() => {
  'deployment_authorized': false,
  'requires_verified_artifact_inventory': true,
  'workspace_graph_evidence': 'DECLARED_ONLY',
  'actions': [
    {'id':'billing','build':true,'verify':true,'review_migration':false,
      'review_protocol':true,'reconcile_placement':false,'reasons':['contract']}
  ],
  'retirement_candidates': ['legacy'],
};

void main() {
  test('accepts classifier shape without authorizing deployment', () {
    final plan = AdvisoryPlan.parse(jsonEncode(receipt()));
    expect(plan.actions.single.id, 'billing');
    expect(plan.actions.single.build, true);
    expect(plan.retirements, ['legacy']);
  });
  test('rejects authorization, missing flags and duplicate identities', () {
    expect(() => AdvisoryPlan.parse(jsonEncode(receipt()..['deployment_authorized'] = true)), throwsFormatException);
    expect(() => AdvisoryPlan.parse(jsonEncode(receipt()..remove('deployment_authorized'))), throwsFormatException);
    final bad = receipt();
    (bad['actions'] as List).add((bad['actions'] as List).first);
    expect(() => AdvisoryPlan.parse(jsonEncode(bad)), throwsFormatException);
    expect(() => AdvisoryPlan.parse(jsonEncode(receipt()..['retirement_candidates'] = ['billing'])), throwsFormatException);
  });
  testWidgets('renders plan but never enables deploy', (tester) async {
    await tester.pumpWidget(const DeployConsole());
    await tester.enterText(find.byType(TextField), jsonEncode(receipt()));
    await tester.tap(find.text('Inspect plan'));
    await tester.pumpAndSettle();
    expect(find.text('billing'), findsOneWidget);
    final button = tester.widget<FilledButton>(find.widgetWithText(FilledButton, 'Deploy (unavailable)'));
    expect(button.onPressed, isNull);
    await tester.enterText(find.byType(TextField), '{}');
    await tester.tap(find.text('Inspect plan'));
    await tester.pumpAndSettle();
    expect(find.text('billing'), findsNothing);
    expect(find.byKey(const Key('plan-error')), findsOneWidget);
  });
}
