import type { InstallApi } from './model';
import { tickedHarnesses } from './model';
import { EffectNotes } from '../ui';
import { project } from '../fixtures';

export function Done({ api, onOpenDetail }: { api: InstallApi; onOpenDetail: () => void }) {
  const ids = tickedHarnesses(api).map((h) => h.id);
  const where = api.choices.scope === 'global' ? 'everywhere' : `in ${project(api.choices.scope).name}`;
  return (
    <div className="done" role="status">
      <p className="done-title">
        {api.entry.name} is installed {where}
        {api.choices.turnOnNow ? ' and turned on.' : ', turned off.'}
      </p>
      <EffectNotes ids={ids} />
      <div className="actions">
        <button className="btn btn-quiet" onClick={api.undo}>
          Undo install
        </button>
        <button className="btn btn-primary" onClick={onOpenDetail}>
          Open {api.entry.name}
        </button>
      </div>
    </div>
  );
}
