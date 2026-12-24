// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import type { ReactNode } from 'react';
import { BackHeader } from '@/components/common/BackHeader';
import { TableShimmer } from '@/components/common/TableShimmer';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table';
import { useTranslation } from '@/lib/i18n/provider';
import { useItemId } from '@/lib/navigation';
import { useDevicesStore } from '@/store';
import { usePosition } from './usePosition';

interface NetworkTableProps {
  columns: readonly string[];
  rows: readonly ReactNode[][];
  loading: boolean;
}

function NetworkTable({ columns, rows, loading }: NetworkTableProps) {
  const t = useTranslation();
  return (
    <div className="border-b bg-card md:rounded-lg md:border">
      <Table className="table-fixed">
        <TableHeader>
          <TableRow>
            {columns.map((column) => (
              <TableHead key={column}>{column}</TableHead>
            ))}
          </TableRow>
        </TableHeader>
        <TableBody className="wrap-anywhere tabular-nums">
          {loading && <TableShimmer columns={columns.length} />}
          {rows.map((cells, row) => (
            <TableRow key={row}>
              {cells.map((cell, column) => (
                <TableCell key={column}>{cell}</TableCell>
              ))}
            </TableRow>
          ))}
          {!loading && !rows.length && (
            <TableRow className="hover:bg-transparent">
              <TableCell
                colSpan={columns.length}
                className="h-16 text-center text-muted-foreground"
              >
                {t('sharedNoData')}
              </TableCell>
            </TableRow>
          )}
        </TableBody>
      </Table>
    </div>
  );
}

/** The mobile and Wi-Fi networks that a device saw at a position. */
export default function NetworkPage() {
  const position = usePosition(useItemId());
  const deviceName = useDevicesStore((state) => position && state.items[position.deviceId]?.name);
  const { cellTowers = [], wifiAccessPoints = [] } = position?.network ?? {};
  const loading = position === undefined;

  return (
    <div className="flex h-full flex-col">
      <BackHeader title={deviceName} />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto flex max-w-2xl flex-col gap-4 md:py-4">
          <NetworkTable
            columns={['MCC', 'MNC', 'LAC', 'CID']}
            rows={cellTowers.map((cell) => [
              cell.mobileCountryCode,
              cell.mobileNetworkCode,
              cell.locationAreaCode,
              cell.cellId,
            ])}
            loading={loading}
          />
          <NetworkTable
            columns={['MAC', 'RSSI']}
            rows={wifiAccessPoints.map((wifi) => [wifi.macAddress, wifi.signalStrength])}
            loading={loading}
          />
        </div>
      </div>
    </div>
  );
}
