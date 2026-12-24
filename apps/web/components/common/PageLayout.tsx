// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState, type ReactNode } from 'react';
import { usePathname, useSearchParams } from 'next/navigation';
import { ChevronLeftIcon, ChevronRightIcon, MenuIcon } from 'lucide-react';
import { Sheet, SheetContent, SheetTitle } from '@/components/ui/sheet';
import { useDesktop } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import type { TranslationKey } from '@/lib/i18n/types';
import { useNavigate } from '@/lib/navigation';
import { usePersistedState } from '@/lib/use-persisted-state';
import { cn } from '@/lib/utils';
import { BackIcon } from './BackIcon';
import { IconButton } from './IconButton';
import { CompactMenuContext } from './MenuItem';

interface Props {
  menu: ReactNode;
  /** Translation keys, from the section to this page. */
  breadcrumbs: readonly [TranslationKey, ...TranslationKey[]];
  /** Buttons at the end of the page's title bar. */
  actions?: ReactNode;
  children: ReactNode;
}

function DesktopMenu({ menu, title }: { menu: ReactNode; title: string }) {
  const t = useTranslation();
  const navigate = useNavigate();
  const [compact, setCompact] = usePersistedState('compactMenu', false);
  const ToggleIcon = compact ? ChevronRightIcon : ChevronLeftIcon;

  return (
    <nav
      aria-label={title}
      className={cn(
        'flex shrink-0 flex-col border-e bg-sidebar transition-[width] print:hidden',
        compact ? 'w-13' : 'w-60',
      )}
    >
      <div
        className={cn(
          'flex h-12 shrink-0 items-center gap-1 border-b px-2',
          compact && 'justify-center',
        )}
      >
        {!compact && (
          <>
            <IconButton label={t('mapTitle')} onClick={() => navigate('/')}>
              <BackIcon />
            </IconButton>
            <span className="min-w-0 flex-1 truncate font-semibold">{title}</span>
          </>
        )}
        <IconButton
          label={t(compact ? 'fleetExpandMenu' : 'fleetCollapseMenu')}
          onClick={() => setCompact(!compact)}
        >
          <ToggleIcon className="rtl:rotate-180" />
        </IconButton>
      </div>
      <div className="min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
        <CompactMenuContext value={compact}>{menu}</CompactMenuContext>
      </div>
    </nav>
  );
}

function MobileMenu({ menu, title }: { menu: ReactNode; title: string }) {
  const t = useTranslation();
  const pathname = usePathname();
  const searchParams = useSearchParams();
  // The bottom bar links here with ?menu=true, so that the section opens on its menu. The path is
  // kept with the state: once an entry leads to another page, the menu is closed there.
  const [openAt, setOpenAt] = useState(() => (searchParams.has('menu') ? pathname : null));

  return (
    <>
      <IconButton label={t('fleetMenu')} onClick={() => setOpenAt(pathname)}>
        <MenuIcon />
      </IconButton>
      <Sheet open={openAt === pathname} onOpenChange={(open) => setOpenAt(open ? pathname : null)}>
        <SheetContent side="start" aria-describedby={undefined}>
          <SheetTitle className="flex h-12 shrink-0 items-center border-b px-4">{title}</SheetTitle>
          <div className="min-h-0 flex-1 overflow-y-auto">{menu}</div>
        </SheetContent>
      </Sheet>
    </>
  );
}

/** The frame of every settings and report page: a menu of the section and the page next to it. */
export function PageLayout({ menu, breadcrumbs, actions, children }: Props) {
  const t = useTranslation();
  const desktop = useDesktop();
  const section = t(breadcrumbs[0]);
  const title = t(breadcrumbs.at(-1) ?? breadcrumbs[0]);

  return (
    <div className="flex h-full print:block print:h-auto">
      {desktop && <DesktopMenu menu={menu} title={section} />}
      <div className="flex min-w-0 flex-1 flex-col">
        <header className="flex h-12 shrink-0 items-center gap-2 border-b bg-card px-2 md:px-4 print:hidden">
          {!desktop && <MobileMenu menu={menu} title={section} />}
          <h1 className="min-w-0 flex-1 truncate font-semibold">{title}</h1>
          {actions}
        </header>
        <div className="flex min-h-0 flex-1 flex-col overflow-y-auto print:overflow-visible">
          {children}
        </div>
      </div>
    </div>
  );
}
