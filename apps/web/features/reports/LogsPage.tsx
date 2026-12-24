// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { memo, useEffect, useRef, useState } from 'react';
import { ArrowDownToLineIcon, CircleCheckIcon, CircleHelpIcon } from 'lucide-react';
import { IconButton } from '@/components/common/IconButton';
import { ReportLayout } from '@/components/reports/ReportLayout';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table';
import { buildQuery } from '@/lib/api';
import { useTranslation } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';
import type { LogRecord } from '@/lib/types';
import { sessionActions, useSessionStore } from '@/store';

/** A busy server sends dozens of messages per second. Older rows than this are not drawn. */
const maxRows = 1000;

// Rows never change, so a new message only costs the drawing of its own row.
const LogRow = memo(function LogRow({ item }: { item: LogRecord }) {
  const t = useTranslation();
  const navigate = useNavigate();
  const { uniqueId } = item;
  return (
    <TableRow>
      <TableCell>
        {item.deviceId ? (
          <span className="flex size-8 items-center justify-center text-success">
            <CircleCheckIcon className="size-4" />
          </span>
        ) : (
          uniqueId && (
            <IconButton
              label={t('loginRegister')}
              className="text-destructive"
              onClick={() => navigate(`/settings/device?${buildQuery({ uniqueId })}`)}
            >
              <CircleHelpIcon />
            </IconButton>
          )
        )}
      </TableCell>
      <TableCell className="break-all">{uniqueId}</TableCell>
      <TableCell className="break-all">{item.protocol}</TableCell>
      <TableCell className="font-mono text-xs break-all">{item.data}</TableCell>
    </TableRow>
  );
});

/** What devices are sending right now. The server sends it while this page is open. */
export default function LogsPage() {
  const t = useTranslation();
  const items = useSessionStore((state) => state.logs);
  const [follow, setFollow] = useState(false);
  const bottomRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    sessionActions.enableLogs(true);
    return () => sessionActions.enableLogs(false);
  }, []);

  useEffect(() => {
    if (follow) {
      bottomRef.current?.scrollIntoView({ block: 'end', inline: 'nearest' });
    }
  }, [follow, items.length]);

  const skipped = Math.max(0, items.length - maxRows);

  return (
    <ReportLayout
      title="sharedLogs"
      actions={
        <IconButton
          label={t('fleetFollowLogs')}
          variant={follow ? 'default' : 'outline'}
          aria-pressed={follow}
          onClick={() => setFollow(!follow)}
        >
          <ArrowDownToLineIcon />
        </IconButton>
      }
    >
      <Table className="min-w-160 table-fixed">
        <TableHeader>
          <TableRow>
            <TableHead className="w-16" />
            <TableHead className="w-44">{t('deviceIdentifier')}</TableHead>
            <TableHead className="w-28">{t('positionProtocol')}</TableHead>
            <TableHead>{t('commandData')}</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {items.slice(skipped).map((item, index) => (
            <LogRow key={skipped + index} item={item} />
          ))}
          {!items.length && (
            <TableRow className="hover:bg-transparent">
              <TableCell colSpan={4} className="h-24 text-center text-muted-foreground">
                {t('sharedNoData')}
              </TableCell>
            </TableRow>
          )}
        </TableBody>
      </Table>
      <div ref={bottomRef} />
    </ReportLayout>
  );
}
