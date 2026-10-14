import { Toggle } from '../components';
import { useStore } from '../store';
import type { Scheduler } from '../types';

function SectionLabel({ children }: { children: string }) {
  return (
    <div
      style={{
        fontSize: 11,
        fontWeight: 600,
        color: 'var(--t2)',
        letterSpacing: 0.5,
        textTransform: 'uppercase',
        padding: '0 4px',
      }}
    >
      {children}
    </div>
  );
}

function ToggleRow({
  title,
  caption,
  on,
  onClick,
  last,
}: {
  title: string;
  caption?: string;
  on: boolean;
  onClick: () => void;
  last?: boolean;
}) {
  return (
    <div
      style={{
        display: 'flex',
        alignItems: 'center',
        gap: 12,
        padding: '11px 0',
        borderBottom: last ? 'none' : '1px solid var(--sep)',
      }}
    >
      <div style={{ flex: 1 }}>
        <div style={{ fontSize: 13, color: 'var(--text)' }}>{title}</div>
        {caption && (
          <div style={{ fontSize: 11, color: 'var(--t2)', marginTop: 2, lineHeight: 1.4 }}>{caption}</div>
        )}
      </div>
      <Toggle on={on} onClick={onClick} />
    </div>
  );
}

function Radio({
  selected,
  onClick,
  children,
}: {
  selected: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button
      className="btn-text"
      onClick={onClick}
      style={{ display: 'flex', alignItems: 'flex-start', gap: 10, padding: '2px 0', textAlign: 'left' }}
    >
      <span
        style={{
          width: 16,
          height: 16,
          borderRadius: '50%',
          border: `1.5px solid ${selected ? 'var(--accent)' : 'var(--t2)'}`,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          flexShrink: 0,
          marginTop: 1,
        }}
      >
        <span
          style={{
            width: 8,
            height: 8,
            borderRadius: '50%',
            background: selected ? 'var(--accent)' : 'transparent',
          }}
        />
      </span>
      <span style={{ fontSize: 12.5, color: 'var(--text)', lineHeight: 1.4 }}>{children}</span>
    </button>
  );
}

const Dim = ({ children }: { children: React.ReactNode }) => (
  <span style={{ color: 'var(--t2)' }}>{children}</span>
);

export function Settings() {
  const { state, setSettings, setSched, toggleKeyShown, toggleAdv, rerunSetup } = useStore();
  const s = state.settings;
  const radio = (sched: Scheduler) => ({
    selected: s.sched === sched,
    onClick: () => setSched(sched),
  });

  return (
    <div style={{ flex: 1, display: 'flex', flexDirection: 'column', padding: 20, gap: 14 }}>
      <div style={{ fontSize: 20, fontWeight: 700, color: 'var(--text)', letterSpacing: -0.3 }}>Settings</div>

      <div style={{ display: 'flex', flexDirection: 'column', gap: 7 }}>
        <SectionLabel>Server</SectionLabel>
        <div className="card" style={{ padding: '4px 14px' }}>
          <div
            style={{
              display: 'flex',
              flexDirection: 'column',
              gap: 5,
              padding: '10px 0',
              borderBottom: '1px solid var(--sep)',
            }}
          >
            <label style={{ fontSize: 12, color: 'var(--t2)' }}>Address</label>
            <input
              className="input-fill"
              value={s.serverAddr}
              onChange={(e) => setSettings({ serverAddr: e.target.value })}
            />
          </div>
          <div
            style={{
              display: 'flex',
              flexDirection: 'column',
              gap: 5,
              padding: '10px 0',
              borderBottom: '1px solid var(--sep)',
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center' }}>
              <label style={{ flex: 1, fontSize: 12, color: 'var(--t2)' }}>Access key</label>
              <button
                className="btn-text"
                onClick={toggleKeyShown}
                style={{ color: 'var(--accent)', fontSize: 12, padding: 0 }}
              >
                {state.keyShown ? 'Hide' : 'Show'}
              </button>
            </div>
            <input
              className="input-fill"
              type={state.keyShown ? 'text' : 'password'}
              value={s.authKey}
              onChange={(e) => setSettings({ authKey: e.target.value })}
            />
          </div>
          <ToggleRow
            title="Trust self-signed certificate"
            caption="Only for test servers you own"
            on={s.insecure}
            onClick={() => setSettings({ insecure: !s.insecure })}
            last
          />
        </div>
      </div>

      <div style={{ display: 'flex', flexDirection: 'column', gap: 7 }}>
        <SectionLabel>Protection</SectionLabel>
        <div className="card" style={{ padding: '4px 14px' }}>
          <ToggleRow
            title="Kill switch"
            caption="If the VPN drops, block all traffic so nothing leaks"
            on={s.killSwitch}
            onClick={() => setSettings({ killSwitch: !s.killSwitch })}
          />
          <ToggleRow
            title="Reconnect automatically"
            caption="Retry every 5 seconds if the server is unreachable"
            on={s.autoRe}
            onClick={() => setSettings({ autoRe: !s.autoRe })}
          />
          <ToggleRow
            title="Private DNS"
            caption={`Send name lookups through the tunnel (${s.dns}) so they can’t leak`}
            on={s.dnsOn}
            onClick={() => setSettings({ dnsOn: !s.dnsOn })}
            last
          />
        </div>
      </div>

      <div style={{ display: 'flex', flexDirection: 'column', gap: 7 }}>
        <button
          className="btn-text"
          onClick={toggleAdv}
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: 6,
            fontSize: 11,
            fontWeight: 600,
            color: 'var(--t2)',
            letterSpacing: 0.5,
            textTransform: 'uppercase',
            padding: '0 4px',
          }}
        >
          Advanced
          <span
            style={{
              display: 'inline-block',
              transform: `rotate(${state.advOpen ? 90 : 0}deg)`,
              transition: 'transform 0.2s',
              fontSize: 10,
            }}
          >
            ▶
          </span>
        </button>
        {state.advOpen && (
          <div className="card" style={{ padding: '4px 14px' }}>
            <div
              style={{
                display: 'flex',
                flexDirection: 'column',
                gap: 8,
                padding: '11px 0',
                borderBottom: '1px solid var(--sep)',
              }}
            >
              <div style={{ fontSize: 13, color: 'var(--text)' }}>How traffic is split</div>
              <Radio {...radio('wlb')}>
                Balanced <Dim>(recommended) — by each connection’s capacity</Dim>
              </Radio>
              <Radio {...radio('minrtt')}>
                Lowest delay <Dim>— always pick the fastest-responding path</Dim>
              </Radio>
              <Radio {...radio('backup_fec')}>
                Extra reliable <Dim>— adds recovery data (experimental)</Dim>
              </Radio>
            </div>
            <ToggleRow
              title="IPv6 inside the tunnel"
              on={s.ipv6}
              onClick={() => setSettings({ ipv6: !s.ipv6 })}
              last
            />
          </div>
        )}
      </div>

      <button
        className="btn-text"
        onClick={rerunSetup}
        style={{
          borderRadius: 12,
          background: 'var(--card)',
          color: 'var(--accent)',
          fontSize: 13,
          fontWeight: 500,
          padding: 12,
        }}
      >
        Run setup assistant again
      </button>
      <div style={{ fontSize: 10.5, color: 'var(--t2)', textAlign: 'center', paddingBottom: 6 }}>
        mqvpn 0.17.0 · MASQUE over Multipath QUIC
      </div>
    </div>
  );
}
