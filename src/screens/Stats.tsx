import { ShareRow } from '../components';
import { activePathViews, chartView, CHART_H, CHART_W } from '../derive';
import { StatsEmptyIcon } from '../icons';
import { fmtEl, fmtMB, fmtMbps, useStore } from '../store';

function DetailRow({ label, value, last }: { label: string; value: string; last?: boolean }) {
  return (
    <div style={{ display: 'flex', padding: '10px 0', borderBottom: last ? 'none' : '1px solid var(--sep)' }}>
      <span style={{ flex: 1, fontSize: 12.5, color: 'var(--t2)' }}>{label}</span>
      <span style={{ fontSize: 12.5, color: 'var(--text)', fontWeight: 500, fontVariantNumeric: 'tabular-nums' }}>
        {value}
      </span>
    </div>
  );
}

export function Stats() {
  const { state, nav } = useStore();
  const isOn = state.conn === 'on';
  const active = activePathViews(state);
  const chart = chartView(state);
  const dlNow = state.dl.length ? state.dl[state.dl.length - 1] : 0;
  const ulNow = state.ul.length ? state.ul[state.ul.length - 1] : 0;

  return (
    <div style={{ flex: 1, display: 'flex', flexDirection: 'column', padding: 20, gap: 12 }}>
      <div style={{ fontSize: 20, fontWeight: 700, color: 'var(--text)', letterSpacing: -0.3 }}>Statistics</div>
      {isOn ? (
        <>
          <div className="card" style={{ padding: 14, display: 'flex', flexDirection: 'column', gap: 8 }}>
            <div style={{ display: 'flex', alignItems: 'baseline' }}>
              <div style={{ flex: 1, fontSize: 12, fontWeight: 600, color: 'var(--text)' }}>
                Throughput <span style={{ fontWeight: 400, color: 'var(--t2)' }}>· last 30 s</span>
              </div>
              <div style={{ fontSize: 10.5, color: 'var(--t2)' }}>{chart.yMaxLabel}</div>
            </div>
            <svg
              viewBox={`0 0 ${CHART_W} ${CHART_H}`}
              preserveAspectRatio="none"
              style={{ display: 'block', width: '100%', height: CHART_H }}
            >
              <polygon points={chart.dlArea} fill="var(--accent)" opacity="0.13" />
              <polyline points={chart.dlPts} fill="none" stroke="var(--accent)" strokeWidth="2" strokeLinejoin="round" />
              <polyline points={chart.ulPts} fill="none" stroke="var(--green)" strokeWidth="2" strokeLinejoin="round" />
            </svg>
            <div style={{ display: 'flex', gap: 14 }}>
              <span style={{ fontSize: 11, color: 'var(--t2)', display: 'flex', alignItems: 'center', gap: 5 }}>
                <span style={{ width: 8, height: 3, borderRadius: 2, background: 'var(--accent)' }} />
                Download {fmtMbps(dlNow)} Mbps
              </span>
              <span style={{ fontSize: 11, color: 'var(--t2)', display: 'flex', alignItems: 'center', gap: 5 }}>
                <span style={{ width: 8, height: 3, borderRadius: 2, background: 'var(--green)' }} />
                Upload {fmtMbps(ulNow)} Mbps
              </span>
            </div>
          </div>
          <div className="card" style={{ padding: '4px 14px' }}>
            <DetailRow label="Session time" value={fmtEl(state.elapsed)} />
            <DetailRow label="Data received" value={fmtMB(state.totDl)} />
            <DetailRow label="Data sent" value={fmtMB(state.totUl)} />
            <DetailRow label="Latency" value={`${Math.round(state.latency)} ms`} />
            <DetailRow label="Packet loss" value="0.0%" last />
          </div>
          <div className="card" style={{ padding: '12px 14px', display: 'flex', flexDirection: 'column', gap: 10 }}>
            <div style={{ fontSize: 12, fontWeight: 600, color: 'var(--text)' }}>Share per connection</div>
            {active.map((p) => (
              <ShareRow key={p.id} path={p} right={p.barPct} rightWidth={36} />
            ))}
          </div>
        </>
      ) : (
        <div
          style={{
            flex: 1,
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            gap: 10,
            color: 'var(--t2)',
          }}
        >
          <StatsEmptyIcon />
          <div style={{ fontSize: 13 }}>Connect to see live statistics</div>
          <button
            className="btn-text"
            onClick={() => nav('home')}
            style={{ color: 'var(--accent)', fontSize: 13, fontWeight: 500 }}
          >
            Go to Home
          </button>
        </div>
      )}
    </div>
  );
}
