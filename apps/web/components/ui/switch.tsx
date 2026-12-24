'use client';

import type * as React from 'react';
import { Switch as SwitchPrimitive } from 'radix-ui';
import { cn } from '@/lib/utils';

function Switch({ className, ...props }: React.ComponentProps<typeof SwitchPrimitive.Root>) {
  return (
    <SwitchPrimitive.Root
      data-slot="switch"
      className={cn(
        'peer inline-flex h-4.5 w-8 shrink-0 items-center rounded-full border border-transparent transition-colors outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50 data-[state=checked]:bg-primary data-[state=unchecked]:bg-input',
        className,
      )}
      {...props}
    >
      <SwitchPrimitive.Thumb className="pointer-events-none block size-3.5 rounded-full bg-card ring-0 transition-transform data-[state=checked]:translate-x-3.75 data-[state=unchecked]:translate-x-0.25 rtl:data-[state=checked]:-translate-x-3.75 rtl:data-[state=unchecked]:-translate-x-0.25" />
    </SwitchPrimitive.Root>
  );
}

export { Switch };
