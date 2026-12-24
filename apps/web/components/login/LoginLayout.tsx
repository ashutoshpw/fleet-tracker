// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import type { ReactNode } from 'react';
import { useDarkMode } from '@/components/app/ThemeController';
import { useServer } from '@/store';
import { FleetMark } from './FleetMark';

function Logo() {
  const { logo, logoInverted, title } = useServer().attributes;
  const dark = useDarkMode();
  const image = (dark && logoInverted) || logo;
  if (image) {
    // The administrator sets any address here, so Next's image optimizer cannot be used.
    // eslint-disable-next-line @next/next/no-img-element
    return <img src={image} alt={title || ''} className="max-h-20 max-w-60 self-start" />;
  }
  return (
    <div className="flex items-center gap-2.5">
      <FleetMark className="size-8 text-primary" />
      <span className="text-lg font-semibold tracking-tight">{title || 'Fleet'}</span>
    </div>
  );
}

interface Props {
  title: ReactNode;
  description?: ReactNode;
  /** Small controls in the top corner, such as the language. */
  options?: ReactNode;
  children: ReactNode;
}

/** The frame of the pages that work without a session. */
export function LoginLayout({ title, description, options, children }: Props) {
  return (
    <main className="flex h-full flex-col overflow-y-auto">
      <div className="flex h-14 shrink-0 items-center justify-end gap-1 px-4">{options}</div>
      <div className="mx-auto flex w-full max-w-sm flex-1 flex-col justify-center gap-6 px-5 pb-24">
        <Logo />
        <div className="flex flex-col gap-1">
          <h1 className="text-xl font-semibold tracking-tight">{title}</h1>
          {description && <p className="text-muted-foreground">{description}</p>}
        </div>
        {children}
      </div>
    </main>
  );
}
