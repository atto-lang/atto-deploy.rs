import 'package:flutter/material.dart';
import 'plan.dart';

void main() => runApp(const DeployConsole());

class DeployConsole extends StatelessWidget {
  const DeployConsole({super.key});
  @override
  Widget build(BuildContext context) => MaterialApp(
    title: 'Atto Deploy Console',
    theme: ThemeData(colorScheme: ColorScheme.fromSeed(seedColor: Colors.teal, brightness: Brightness.dark), useMaterial3: true),
    home: const PlanPage(),
  );
}

class PlanPage extends StatefulWidget {
  const PlanPage({super.key});
  @override
  State<PlanPage> createState() => _PlanPageState();
}

class _PlanPageState extends State<PlanPage> {
  final input = TextEditingController();
  AdvisoryPlan? plan;
  String? error;
  bool onlyChanges = false;

  @override
  void dispose() {
    input.dispose();
    super.dispose();
  }

  void load() {
    setState(() {
      plan = null;
      error = null;
      try {
        plan = AdvisoryPlan.parse(input.text);
      } on FormatException catch (e) {
        error = e.message;
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final p = plan;
    final rows = p?.actions.where((a) => !onlyChanges || a.build || a.verify ||
        a.migration || a.protocol || a.placement).toList() ?? <PlanAction>[];
    return Scaffold(
      appBar: AppBar(title: const Text('Atto Deploy Console')),
      body: ListView(
        padding: const EdgeInsets.all(24),
        children: [
          Text('Deployment plans', style: Theme.of(context).textTheme.headlineMedium),
          const Text('Offline advisory preview. No provider connection or live deployment authority.'),
          const SizedBox(height: 16),
          TextField(controller: input, maxLines: 5,
            onChanged: (_) => setState(() { plan = null; error = null; }),
            decoration: const InputDecoration(border: OutlineInputBorder(), labelText: 'Paste classifier plan JSON')),
          const SizedBox(height: 12),
          Wrap(spacing: 12, runSpacing: 8, children: [
            FilledButton(onPressed: load, child: const Text('Inspect plan')),
            const FilledButton(onPressed: null, child: Text('Deploy (unavailable)')),
            const OutlinedButton(onPressed: null, child: Text('Rollback (unavailable)')),
          ]),
          if (error != null) Text(error!, key: const Key('plan-error'), style: TextStyle(color: Theme.of(context).colorScheme.error)),
          const SizedBox(height: 16),
          if (p != null) ...[
            Text('Graph evidence: ${p.graphEvidence} · artifact inventory not verified'),
            Wrap(spacing: 12, runSpacing: 12, children: [
              _metric('Components', p.actions.length),
              _metric('Rebuild', p.actions.where((a) => a.build).length),
              _metric('Verify', p.actions.where((a) => a.verify).length),
              _metric('Migration review', p.actions.where((a) => a.migration).length),
              _metric('Protocol review', p.actions.where((a) => a.protocol).length),
              _metric('Retirement candidates', p.retirements.length),
            ]),
            SwitchListTile(title: const Text('Only affected components'), value: onlyChanges, onChanged: (v) => setState(() => onlyChanges = v)),
            for (final a in rows)
              Card(child: ExpansionTile(title: Text(a.id), subtitle: Text(a.build ? 'Rebuild candidate' : 'No rebuild indicated'),
                children: [ListTile(title: Text(a.reasons.isEmpty ? 'No declared reasons' : a.reasons.join(', ')),
                  subtitle: Text('Verify: ${a.verify} · Migration review: ${a.migration} · Protocol review: ${a.protocol} · Placement: ${a.placement}'))])),
            if (p.retirements.isNotEmpty) ...[
              const Text('Retirement candidates (not authorized)'),
              for (final id in p.retirements) ListTile(title: Text(id)),
            ],
          ],
          const Divider(),
          const ListTile(title: Text('Deployment history and live monitoring'), subtitle: Text('Unavailable until authenticated deployment receipts and monitoring adapters exist.')),
        ],
      ),
    );
  }

  Widget _metric(String label, int value) => SizedBox(width: 180, child: Card(
    child: Padding(padding: const EdgeInsets.all(16), child: Column(crossAxisAlignment: CrossAxisAlignment.start,
      children: [Text(label), Text('$value', style: Theme.of(context).textTheme.headlineMedium)])),
  ));
}
