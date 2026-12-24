'use client';

import { ChevronDownIcon } from 'lucide-react';
import { Button } from '@/components/ui/button';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useTranslation } from '@/lib/i18n/provider';

interface Props<T extends string> {
  /** Titles by key. The button shows the selected one. */
  options: Partial<Record<T, string>>;
  selected: T;
  onSelect: (key: T) => void;
  onClick: (key: T) => void;
  disabled?: boolean;
}

/** A button with a menu that changes what it does. */
export function SplitButton<T extends string>({
  options,
  selected,
  onSelect,
  onClick,
  disabled,
}: Props<T>) {
  const t = useTranslation();
  return (
    <div className="flex w-full">
      <Button
        className="min-w-0 flex-1 rounded-e-none"
        disabled={disabled}
        onClick={() => onClick(selected)}
      >
        <span className="truncate">{options[selected]}</span>
      </Button>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button
            aria-label={t('fleetActions')}
            className="rounded-s-none border-s border-primary-foreground/25 px-2"
          >
            <ChevronDownIcon />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          {(Object.entries(options) as [T, string][]).map(([key, title]) => (
            <DropdownMenuItem key={key} onSelect={() => onSelect(key)}>
              {title}
            </DropdownMenuItem>
          ))}
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}
