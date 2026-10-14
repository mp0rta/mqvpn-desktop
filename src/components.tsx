import { useStore } from './store';
import { BANNER_BG, titleDotColor, type PathView } from './derive';
import {
  MoonIcon,
  SunIcon,
  TabHomeIcon,
  TabPathsIcon,
  TabSettingsIcon,
  TabStatsIcon,
} from './icons';
import type { Role, Screen } from './types';

export function Toggle({ on, onClick }: { on: boolean; onClick: () => void }) {
  return (
    <button
      className="toggle"
      style={{ background: on ? 'var(--green)' : 'var(--fill2)' }}
      onClick={onClick}
    >
      <span className="knob" style={{ transform: `translateX(${on ? 16 : 0}px)` }} />
    </button>
  );
}

export function Segmented({ value, onChange }: { value: Role; onChange: (r: Role) => void }) {
  const opts: { role: Role; label: string }[] = [
    { role: 'use', label: 'Use' },
    { role: 'backup', label: 'Backup' },
    { role: 'off', label: 'Off' },
  ];
  return (
    <div className="seg">
      {opts.map((o) => (
        <button
          key={o.role}
          className={value === o.role ? 'selected' : undefined}
          onClick={() => onChange(o.role)}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

/** Path name + contribution bar + right-aligned text (Home / Stats share rows). */
export function ShareRow({
  path,
  right,
  rightWidth,
}: {
  path: PathView;
  right: string;
  rightWidth: number;
}) {
  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
      <span style={{ fontSize: 11.5, color: 'var(--t2)', width: 64 }}>{path.name}</span>
      <div style={{ flex: 1, height: 5, borderRadius: 3, background: 'var(--fill)', overflow: 'hidden' }}>
        <div
          style={{
            height: '100%',
            borderRadius: 3,
            background: path.color,
            width: path.barPct,
            transition: 'width 0.4s',
          }}
        />
      </div>
      <span
        style={{
          fontSize: 11,
          color: 'var(--t2)',
          width: rightWidth,
          textAlign: 'right',
          fontVariantNumeric: 'tabular-nums',
        }}
      >
        {right}
      </span>
    </div>
  );
}

export function Header() {
  const { state, theme, toggleTheme } = useStore();
  return (
    <div className="header">
      {/* left spacer keeps the title centered against the theme button */}
      <span style={{ width: 26, flexShrink: 0 }} />
      <div style={{ flex: 1, display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 7 }}>
        <span
          style={{
            width: 7,
            height: 7,
            borderRadius: '50%',
            background: titleDotColor(state),
            transition: 'background 0.3s',
          }}
        />
        <span style={{ fontSize: 13, fontWeight: 600, color: 'var(--text)' }}>mqvpn</span>
      </div>
      <button className="icon-btn" title="Toggle appearance" onClick={toggleTheme}>
        {theme === 'light' ? <MoonIcon /> : <SunIcon />}
      </button>
    </div>
  );
}

export function Banner() {
  const { state } = useStore();
  if (!state.banner) return null;
  return (
    <div className="banner" style={{ background: BANNER_BG[state.banner.kind] }}>
      {state.banner.text}
    </div>
  );
}

const TABS: { screen: Screen; label: string; icon: () => React.ReactNode }[] = [
  { screen: 'home', label: 'Home', icon: TabHomeIcon },
  { screen: 'paths', label: 'Paths', icon: TabPathsIcon },
  { screen: 'stats', label: 'Stats', icon: TabStatsIcon },
  { screen: 'settings', label: 'Settings', icon: TabSettingsIcon },
];

export function TabBar() {
  const { state, nav } = useStore();
  return (
    <div className="tabbar">
      {TABS.map((t) => (
        <button
          key={t.screen}
          onClick={() => nav(t.screen)}
          style={{ color: state.screen === t.screen ? 'var(--accent)' : 'var(--t2)' }}
        >
          {t.icon()}
          <span style={{ fontSize: 10, fontWeight: 500 }}>{t.label}</span>
        </button>
      ))}
    </div>
  );
}
