// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { BackHeader } from '@/components/common/BackHeader';
import { PositionValue } from '@/components/common/PositionValue';
import { TableShimmer } from '@/components/common/TableShimmer';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table';
import { usePositionAttributes } from '@/lib/attributes/usePositionAttributes';
import { useTranslation } from '@/lib/i18n/provider';
import { useItemId } from '@/lib/navigation';
import { useDevicesStore } from '@/store';
import { usePosition } from './usePosition';

/** Everything that is stored of one position. */
export default function PositionPage() {
  const t = useTranslation();
  const definitions = usePositionAttributes(t);
  const position = usePosition(useItemId());
  const deviceName = useDevicesStore((state) => position && state.items[position.deviceId]?.name);

  const properties = position ? Object.keys(position).filter((key) => key !== 'attributes') : [];
  const attributes = Object.keys(position?.attributes ?? {});

  return (
    <div className="flex h-full flex-col">
      <BackHeader title={deviceName} />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto max-w-3xl bg-card md:my-4 md:rounded-lg md:border">
          <Table className="table-fixed">
            <TableHeader>
              <TableRow>
                <TableHead>{t('stateName')}</TableHead>
                <TableHead>{t('sharedName')}</TableHead>
                <TableHead>{t('stateValue')}</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody className="wrap-anywhere">
              {position === undefined && <TableShimmer columns={3} />}
              {position &&
                [...properties, ...attributes].map((key, index) => (
                  // An attribute may have the name of a property.
                  <TableRow key={index}>
                    <TableCell className="text-muted-foreground">{key}</TableCell>
                    <TableCell className="font-medium">{definitions[key]?.name}</TableCell>
                    <TableCell className="tabular-nums">
                      <PositionValue
                        position={position}
                        {...(index < properties.length ? { property: key } : { attribute: key })}
                      />
                    </TableCell>
                  </TableRow>
                ))}
              {position === null && (
                <TableRow className="hover:bg-transparent">
                  <TableCell colSpan={3} className="h-24 text-center text-muted-foreground">
                    {t('sharedNoData')}
                  </TableCell>
                </TableRow>
              )}
            </TableBody>
          </Table>
        </div>
      </div>
    </div>
  );
}
