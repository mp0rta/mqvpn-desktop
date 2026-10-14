import { Segmented } from '../components';
import { pathViews } from '../derive';
import { PathIcon } from '../icons';
import { useStore } from '../store';

export function Paths() {
  const { state, setRole, simulateDrop } = useStore();
  const isOn = state.conn === 'on';

  return (
    <div style={{ flex: 1, display: 'flex', flexDirection: 'column', padding: 20, gap: 12 }}>
      <div style={{ fontSize: 20, fontWeight: 700, color: 'var(--text)', letterSpacing: -0.3 }}>Paths</div>
      <div style={{ fontSize: 12.5, color: 'var(--t2)', lineHeight: 1.5 }}>
        <b style={{ color: 'var(--text)', fontWeight: 600 }}>Use</b> carries your traffic.{' '}
        <b style={{ color: 'var(--text)', fontWeight: 600 }}>Backup</b> stays ready and takes over instantly if a
        connection fails.
      </div>
      {pathViews(state).map((p) => (
        <div
          key={p.id}
          className="card"
          style={{ padding: '12px 14px', display: 'flex', flexDirection: 'column', gap: 10, opacity: p.opacity }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
            <PathIcon kind={p.id} size={22} color={p.color} />
            <div style={{ flex: 1, minWidth: 0 }}>
              <div style={{ fontSize: 14, fontWeight: 600, color: 'var(--text)' }}>{p.name}</div>
              <div style={{ fontSize: 11, color: 'var(--t2)' }}>{p.sub}</div>
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
              <span
                style={{
                  width: 8,
                  height: 8,
                  borderRadius: '50%',
                  background: p.dotColor,
                  transition: 'background 0.3s',
                }}
              />
              <span style={{ fontSize: 12, color: 'var(--t2)' }}>{p.statusLabel}</span>
            </div>
          </div>
          {p.showBar && (
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <div style={{ flex: 1, height: 6, borderRadius: 3, background: 'var(--fill)', overflow: 'hidden' }}>
                <div
                  style={{
                    height: '100%',
                    borderRadius: 3,
                    background: p.color,
                    width: p.barPct,
                    transition: 'width 0.4s',
                  }}
                />
              </div>
              <span
                style={{
                  fontSize: 11,
                  color: 'var(--t2)',
                  width: 70,
                  textAlign: 'right',
                  fontVariantNumeric: 'tabular-nums',
                }}
              >
                {p.rateText}
              </span>
            </div>
          )}
          {p.avail && <Segmented value={p.role} onChange={(role) => setRole(p.id, role)} />}
        </div>
      ))}
      <div style={{ flex: 1 }} />
      {import.meta.env.DEV && isOn && (
        <button className="btn-ghost" onClick={simulateDrop}>
          Demo: simulate a Wi‑Fi drop
        </button>
      )}
    </div>
  );
}
