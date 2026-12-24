'use client';

import type { ReactNode } from 'react';
import { useTranslation } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';
import { BackIcon } from './BackIcon';
import { IconButton } from './IconButton';

interface Props {
  title: ReactNode;
  /** A path. Without it, the button goes back to the previous page. */
  backTo?: string;
  /** Buttons at the end. */
  children?: ReactNode;
}

/** The title bar of a page that stands on its own, outside of settings and reports. */
export function BackHeader({ title, backTo, children }: Props) {
  const t = useTranslation();
  const navigate = useNavigate();
  return (
    <header className="flex h-12 shrink-0 items-center gap-2 border-b bg-card px-2">
      <IconButton label={t('fleetBack')} onClick={() => navigate(backTo ?? -1)}>
        <BackIcon />
      </IconButton>
      <h1 className="min-w-0 flex-1 truncate font-semibold">{title}</h1>
      {children}
    </header>
  );
}
