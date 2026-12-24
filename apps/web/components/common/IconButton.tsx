'use client';

import type * as React from 'react';
import { Button } from '@/components/ui/button';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';

type Props = Omit<React.ComponentProps<typeof Button>, 'aria-label'> & {
  /** What the button does. Read out by screen readers and shown on hover. */
  label: string;
};

export function IconButton({ label, variant = 'ghost', size = 'icon-sm', ...props }: Props) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Button aria-label={label} variant={variant} size={size} {...props} />
      </TooltipTrigger>
      <TooltipContent>{label}</TooltipContent>
    </Tooltip>
  );
}
