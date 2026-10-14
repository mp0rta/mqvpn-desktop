import { ShareRow } from '../components';
import { activePathViews, statusView } from '../derive';
import { CrossedShieldIcon, PowerIcon } from '../icons';
import { fmtMbps, useStore } from '../store';

export function Home() {
  const { state, toggleConn, nav } = useStore();
  const isOn = state.conn === 'on';
  const isConnecting = state.conn === 'connecting';
  const status = statusView(state);
  const active = activePathViews(state);
  const dlNow = state.dl.length ? state.dl[state.dl.length - 1] : 0;
  const ulNow = state.ul.length ? state.ul[state.ul.length - 1] : 0;
  const usingCount = active.filter((p) => p.rate > 1).length;

  return (
    <div
      style={{
        flex: 1,
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        padding: '26px 20px 16px',
      }}
    >
      <button
        className="connect-btn"
        onClick={toggleConn}
        style={{
          background: isOn ? 'var(--green)' : 'var(--accent)',
          boxShadow: `0 10px 30px ${isOn ? 'rgba(52,199,89,0.35)' : 'rgba(0,113,227,0.3)'}`,
        }}
      >
        {isConnecting && (
          <svg
            width="164"
            height="164"
            viewBox="0 0 164 164"
            style={{ position: 'absolute', top: -8, left: -8, animation: 'spin 1.1s linear infinite' }}
          >
            <circle
              cx="82"
              cy="82"
              r="78"
              fill="none"
              stroke="var(--accent)"
              strokeWidth="3"
              strokeDasharray="120 370"
              strokeLinecap="round"
              opacity="0.8"
            />
          </svg>
        )}
        <PowerIcon />
      </button>
      <div style={{ fontSize: 22, fontWeight: 700, color: 'var(--text)', letterSpacing: -0.3, marginTop: 22 }}>
        {status.title}
      </div>
      <div
        style={{
          fontSize: 13,
          color: status.subColor,
          marginTop: 5,
          textAlign: 'center',
          animation: status.pulsing ? 'pulse 1.2s ease-in-out infinite' : 'none',
        }}
      >
        {status.sub}
      </div>

      {isOn && (
        <>
          <div style={{ display: 'flex', gap: 10, width: '100%', marginTop: 22 }}>
            <div className="card" style={{ flex: 1, padding: '12px 14px', display: 'flex', flexDirection: 'column', gap: 2 }}>
              <div style={{ fontSize: 11, color: 'var(--t2)', display: 'flex', alignItems: 'center', gap: 5 }}>
                <span style={{ color: 'var(--accent)', fontWeight: 700 }}>↓</span> Download
              </div>
              <div style={{ fontSize: 19, fontWeight: 700, color: 'var(--text)', fontVariantNumeric: 'tabular-nums' }}>
                {fmtMbps(dlNow)} <span style={{ fontSize: 11, fontWeight: 500, color: 'var(--t2)' }}>Mbps</span>
              </div>
            </div>
            <div className="card" style={{ flex: 1, padding: '12px 14px', display: 'flex', flexDirection: 'column', gap: 2 }}>
              <div style={{ fontSize: 11, color: 'var(--t2)', display: 'flex', alignItems: 'center', gap: 5 }}>
                <span style={{ color: 'var(--green)', fontWeight: 700 }}>↑</span> Upload
              </div>
              <div style={{ fontSize: 19, fontWeight: 700, color: 'var(--text)', fontVariantNumeric: 'tabular-nums' }}>
                {fmtMbps(ulNow)} <span style={{ fontSize: 11, fontWeight: 500, color: 'var(--t2)' }}>Mbps</span>
              </div>
            </div>
          </div>
          <div
            className="card"
            style={{ width: '100%', marginTop: 10, padding: '12px 14px', display: 'flex', flexDirection: 'column', gap: 10 }}
          >
            <div style={{ display: 'flex', alignItems: 'center' }}>
              <div style={{ flex: 1, fontSize: 12, fontWeight: 600, color: 'var(--text)' }}>
                Using {usingCount} of {active.length} connections
              </div>
              <button
                className="btn-text"
                onClick={() => nav('paths')}
                style={{ color: 'var(--accent)', fontSize: 12, padding: 0 }}
              >
                Manage
              </button>
            </div>
            {active.map((p) => (
              <ShareRow key={p.id} path={p} right={p.rateText} rightWidth={66} />
            ))}
          </div>
        </>
      )}

      {state.conn === 'off' && (
        <div
          className="card"
          style={{ width: '100%', marginTop: 22, padding: 14, display: 'flex', gap: 12, alignItems: 'flex-start' }}
        >
          <CrossedShieldIcon />
          <div style={{ fontSize: 12.5, color: 'var(--t2)', lineHeight: 1.5 }}>
            Your traffic is <b style={{ color: 'var(--text)', fontWeight: 600 }}>not encrypted</b> right now. Connect to
            protect it and combine your connections.
          </div>
        </div>
      )}

      <div style={{ flex: 1 }} />
      <button
        className="btn-text"
        onClick={() => nav('settings')}
        style={{ color: 'var(--t2)', fontSize: 12, padding: 8, marginTop: 12 }}
      >
        Server&ensp;
        <span style={{ color: 'var(--text)', fontWeight: 500 }}>{state.settings.serverAddr}</span>&ensp;
        <span style={{ color: 'var(--accent)' }}>Change</span>
      </button>
    </div>
  );
}
