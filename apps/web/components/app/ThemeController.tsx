// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect } from 'react';
import { usePathname } from 'next/navigation';
import { isHexColor, readableTextColor } from '@/lib/color';
import { useMediaQuery } from '@/lib/hooks';
import { useAttributePreference } from '@/lib/preferences';
import { useSessionStore } from '@/store';

/** Read by the script in app/layout.tsx, so that a page never flashes in the wrong theme. */
export const darkStorageKey = 'dark';

export const useDarkMode = (): boolean => {
  const prefersDark = useMediaQuery('(prefers-color-scheme: dark)');
  return useAttributePreference('darkMode', prefersDark);
};

/** Applies dark mode and the name and colours that the administrator has set for this server. */
export function ThemeController() {
  const dark = useDarkMode();
  const pathname = usePathname();
  const title = useSessionStore((state) => state.server?.attributes.title);
  const primary = useSessionStore((state) => state.server?.attributes.colorPrimary);

  useEffect(() => {
    document.documentElement.classList.toggle('dark', dark);
    window.localStorage.setItem(darkStorageKey, String(dark));
  }, [dark]);

  useEffect(() => {
    const { style } = document.documentElement;
    if (isHexColor(primary)) {
      style.setProperty('--primary', primary);
      style.setProperty('--primary-foreground', readableTextColor(primary));
      style.setProperty('--ring', primary);
    }
    return () => {
      ['--primary', '--primary-foreground', '--ring'].forEach((it) => style.removeProperty(it));
    };
  }, [primary]);

  useEffect(() => {
    if (title) {
      document.title = title;
    }
    // Next sets the title from the page's metadata on every navigation.
  }, [title, pathname]);

  return null;
}
