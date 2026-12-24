// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { createContext, use, type ReactNode } from 'react';
import Link from 'next/link';
import type { LucideIcon } from 'lucide-react';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { cn } from '@/lib/utils';

/** True while the side menu only shows icons. */
export const CompactMenuContext = createContext(false);

interface Props {
  title: string;
  link: string;
  icon: LucideIcon;
  selected?: boolean;
}

/** An entry of a side menu. Addresses of other sites open in a new tab. */
export function MenuItem({ title, link, icon: Icon, selected = false }: Props) {
  const compact = use(CompactMenuContext);
  const className = cn(
    'flex h-8 items-center gap-3 rounded-md px-2.5 text-sm text-sidebar-foreground outline-none hover:bg-accent focus-visible:ring-[3px] focus-visible:ring-ring/50',
    selected &&
      'bg-sidebar-accent font-medium text-sidebar-accent-foreground hover:bg-sidebar-accent',
    compact && 'justify-center px-0',
  );
  const content = (
    <>
      <Icon className={cn('size-4 shrink-0', !selected && 'text-muted-foreground')} aria-hidden />
      <span className={cn('truncate', compact && 'sr-only')}>{title}</span>
    </>
  );
  const element = link.startsWith('/') ? (
    <Link href={link} className={className} aria-current={selected ? 'page' : undefined}>
      {content}
    </Link>
  ) : /^(https?|mailto|tel):/i.test(link) ? (
    <a href={link} className={className} target="_blank" rel="noreferrer">
      {content}
    </a>
  ) : null;

  if (!element) {
    return null;
  }
  return (
    <li>
      {compact ? (
        <Tooltip>
          <TooltipTrigger asChild>{element}</TooltipTrigger>
          <TooltipContent side="right">{title}</TooltipContent>
        </Tooltip>
      ) : (
        element
      )}
    </li>
  );
}

export const MenuList = ({ children }: { children: ReactNode }) => (
  <ul className="flex flex-col gap-0.5 p-2">{children}</ul>
);
