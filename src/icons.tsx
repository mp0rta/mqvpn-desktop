// All icons are inline SVG strokes copied from the design mock (24px viewBox).
import type { PathKind } from './types';

export const PATH_ICON_D: Record<PathKind, string> = {
  wifi: 'M2.5 9C8 3.9 16 3.9 21.5 9M5.8 12.6C9.5 9.3 14.5 9.3 18.2 12.6M9.2 16.1C10.9 14.7 13.1 14.7 14.8 16.1M12 19.4l.01 0',
  cell: 'M4.5 18.5v-3M9.5 18.5v-6M14.5 18.5v-9M19.5 18.5v-12',
  eth: 'M4.5 9.5h15v6h-15zM8.5 15.5v3M12 15.5v3M15.5 15.5v3',
};

export function PathIcon({ kind, size, color }: { kind: PathKind; size: number; color: string }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke={color}
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d={PATH_ICON_D[kind]} />
    </svg>
  );
}

export function PowerIcon() {
  return (
    <svg width="52" height="52" viewBox="0 0 24 24" fill="none" stroke="#fff" strokeWidth="2" strokeLinecap="round">
      <path d="M12 3.6v8.4M7 6.3a7.2 7.2 0 1 0 10 0" />
    </svg>
  );
}

export function CrossedShieldIcon() {
  return (
    <svg
      width="20"
      height="20"
      viewBox="0 0 24 24"
      fill="none"
      stroke="var(--t2)"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      style={{ flexShrink: 0, marginTop: 1 }}
    >
      <path d="M12 3l7 2.8v5.4c0 4.4-3 7.4-7 8.8-4-1.4-7-4.4-7-8.8V5.8z M4 4l16 16" />
    </svg>
  );
}

export function MoonIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor">
      <path d="M20.5 14.1A8.5 8.5 0 1 1 9.9 3.5a7 7 0 0 0 10.6 10.6z" />
    </svg>
  );
}

export function SunIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round">
      <circle cx="12" cy="12" r="3.6" />
      <path d="M12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.2 5.2l1.4 1.4M17.4 17.4l1.4 1.4M18.8 5.2l-1.4 1.4M6.6 17.4l-1.4 1.4" />
    </svg>
  );
}

export function TabHomeIcon() {
  return (
    <svg width="21" height="21" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinejoin="round">
      <path d="M12 3.2l6.8 2.7v5.2c0 4.3-2.9 7.2-6.8 8.7-3.9-1.5-6.8-4.4-6.8-8.7V5.9z" />
    </svg>
  );
}

export function TabPathsIcon() {
  return (
    <svg width="21" height="21" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <path d="M3.5 7h5c4 0 5 5 9 5h3M3.5 17h5c4 0 5-5 9-5M17.5 9l3 3-3 3" />
    </svg>
  );
}

export function TabStatsIcon() {
  return (
    <svg width="21" height="21" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
      <path d="M5 19.5v-7M12 19.5v-12M19 19.5v-4" />
    </svg>
  );
}

export function TabSettingsIcon() {
  return (
    <svg width="21" height="21" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round">
      <path d="M4 7.5h8M4 16.5h3M12 16.5h8M17.8 7.5H20" />
      <circle cx="14.8" cy="7.5" r="2.2" />
      <circle cx="9.2" cy="16.5" r="2.2" />
    </svg>
  );
}

export function StatsEmptyIcon() {
  return (
    <svg width="34" height="34" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round">
      <path d="M5 19.5v-7M12 19.5v-12M19 19.5v-4" />
    </svg>
  );
}

/** Setup step 1: three colored lines merging into an accent shield with checkmark. */
export function MergeDiagram() {
  return (
    <svg width="120" height="96" viewBox="0 0 120 96" style={{ alignSelf: 'center' }}>
      <path d="M8 18 C48 18 44 48 74 48" fill="none" stroke="var(--accent)" strokeWidth="3" strokeLinecap="round" />
      <path d="M8 48 H74" fill="none" stroke="var(--green)" strokeWidth="3" strokeLinecap="round" />
      <path d="M8 78 C48 78 44 48 74 48" fill="none" stroke="var(--orange)" strokeWidth="3" strokeLinecap="round" />
      <path d="M96 28 l16 6 v12 c0 10-7 17-16 20.5 C87 63 80 56 80 46 v-12 z" fill="var(--accent)" opacity="0.14" />
      <path d="M96 28 l16 6 v12 c0 10-7 17-16 20.5 C87 63 80 56 80 46 v-12 z" fill="none" stroke="var(--accent)" strokeWidth="2.5" strokeLinejoin="round" />
      <path d="M90 46.5 l4.5 4.5 L103 42" fill="none" stroke="var(--accent)" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}
