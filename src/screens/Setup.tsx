import { Segmented, Toggle } from '../components';
import { pathViews } from '../derive';
import { MergeDiagram, PathIcon } from '../icons';
import { useStore } from '../store';

function Bullet({ children }: { children: React.ReactNode }) {
  return (
    <div style={{ display: 'flex', gap: 10, alignItems: 'flex-start' }}>
      <span style={{ color: 'var(--green)', fontWeight: 700 }}>✓</span>
      <span style={{ fontSize: 13, color: 'var(--text)', lineHeight: 1.5 }}>{children}</span>
    </div>
  );
}

export function Setup() {
  const { state, obNext, obBack, finishSetup, setSettings, toggleKeyShown, setRole } = useStore();
  const s = state.settings;
  const step = state.obStep;

  return (
    <div style={{ flex: 1, display: 'flex', flexDirection: 'column', padding: '24px 24px 20px', overflowY: 'auto' }}>
      <div style={{ fontSize: 11, fontWeight: 600, color: 'var(--t2)', letterSpacing: 0.4 }}>
        Step {step + 1} of 3
      </div>

      {step === 0 && (
        <>
          <div style={{ flex: 1, display: 'flex', flexDirection: 'column', justifyContent: 'center', gap: 18 }}>
            <MergeDiagram />
            <div
              style={{
                fontSize: 22,
                fontWeight: 700,
                color: 'var(--text)',
                textAlign: 'center',
                letterSpacing: -0.3,
                textWrap: 'balance',
              }}
            >
              Several connections.
              <br />
              One steady, secure link.
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
              <Bullet>Uses Wi‑Fi, Ethernet and Cellular at the same time for more speed</Bullet>
              <Bullet>If one connection drops, the others take over instantly — calls and downloads keep going</Bullet>
              <Bullet>All traffic is encrypted, end to end</Bullet>
            </div>
          </div>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
            <button className="btn-primary" onClick={obNext}>
              Get Started
            </button>
            <button className="btn-text" onClick={finishSetup} style={{ color: 'var(--t2)', fontSize: 13, padding: 6 }}>
              Skip setup
            </button>
          </div>
        </>
      )}

      {step === 1 && (
        <>
          <div style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: 16, paddingTop: 14 }}>
            <div style={{ fontSize: 20, fontWeight: 700, color: 'var(--text)', letterSpacing: -0.3 }}>
              Connect to your server
            </div>
            <div style={{ fontSize: 13, color: 'var(--t2)', lineHeight: 1.5 }}>
              Your server admin gives you these two values. On your own server, run{' '}
              <span
                style={{
                  fontFamily: 'ui-monospace, Menlo, monospace',
                  fontSize: 12,
                  background: 'var(--fill)',
                  borderRadius: 4,
                  padding: '1px 5px',
                }}
              >
                mqvpn --genkey
              </span>{' '}
              to create a key.
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
              <label style={{ fontSize: 12, fontWeight: 600, color: 'var(--text)' }}>Server address</label>
              <input
                className="input"
                value={s.serverAddr}
                onChange={(e) => setSettings({ serverAddr: e.target.value })}
              />
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
              <label style={{ fontSize: 12, fontWeight: 600, color: 'var(--text)' }}>Access key</label>
              <input
                className="input"
                type={state.keyShown ? 'text' : 'password'}
                value={s.authKey}
                onChange={(e) => setSettings({ authKey: e.target.value })}
              />
              <button
                className="btn-text"
                onClick={toggleKeyShown}
                style={{ alignSelf: 'flex-start', color: 'var(--accent)', fontSize: 12, padding: '2px 0' }}
              >
                {state.keyShown ? 'Hide' : 'Show'}
              </button>
            </div>
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 12,
                background: 'var(--card)',
                borderRadius: 10,
                padding: '11px 14px',
              }}
            >
              <div style={{ flex: 1 }}>
                <div style={{ fontSize: 13, color: 'var(--text)' }}>Trust self-signed certificate</div>
                <div style={{ fontSize: 11, color: 'var(--t2)', marginTop: 2, lineHeight: 1.4 }}>
                  Only for test servers you own. Turn off once your server has a real certificate.
                </div>
              </div>
              <Toggle on={s.insecure} onClick={() => setSettings({ insecure: !s.insecure })} />
            </div>
          </div>
          <div style={{ display: 'flex', gap: 10 }}>
            <button className="btn-neutral" onClick={obBack}>
              Back
            </button>
            <button className="btn-primary" onClick={obNext} style={{ flex: 1 }}>
              Continue
            </button>
          </div>
        </>
      )}

      {step === 2 && (
        <>
          <div style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: 14, paddingTop: 14 }}>
            <div style={{ fontSize: 20, fontWeight: 700, color: 'var(--text)', letterSpacing: -0.3 }}>
              Your connections
            </div>
            <div style={{ fontSize: 13, color: 'var(--t2)', lineHeight: 1.5 }}>
              We found these on your device. <b style={{ color: 'var(--text)', fontWeight: 600 }}>Use</b> carries
              traffic; <b style={{ color: 'var(--text)', fontWeight: 600 }}>Backup</b> stays ready and takes over
              instantly if a connection fails. Change this anytime in Paths.
            </div>
            {pathViews(state).map((p) => (
              <div
                key={p.id}
                className="card"
                style={{ padding: '12px 14px', display: 'flex', flexDirection: 'column', gap: 10, opacity: p.opacity }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                  <PathIcon kind={p.id} size={20} color={p.color} />
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div style={{ fontSize: 13, fontWeight: 600, color: 'var(--text)' }}>{p.name}</div>
                    <div style={{ fontSize: 11, color: 'var(--t2)' }}>{p.sub}</div>
                  </div>
                </div>
                {p.avail && <Segmented value={p.role} onChange={(role) => setRole(p.id, role)} />}
              </div>
            ))}
          </div>
          <div style={{ display: 'flex', gap: 10 }}>
            <button className="btn-neutral" onClick={obBack}>
              Back
            </button>
            <button className="btn-primary" onClick={finishSetup} style={{ flex: 1 }}>
              Finish Setup
            </button>
          </div>
        </>
      )}
    </div>
  );
}
