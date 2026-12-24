import type * as React from 'react';

/** Fleet's own mark: a position arrow. */
export const FleetMark = (props: React.ComponentProps<'svg'>) => (
  <svg viewBox="0 0 24 24" fill="none" aria-hidden {...props}>
    <rect width="24" height="24" rx="6" fill="currentColor" />
    <path d="M12 5.5 17.2 18 12 15.2 6.8 18Z" fill="var(--background)" />
  </svg>
);
