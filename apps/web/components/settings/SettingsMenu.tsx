// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { usePathname } from 'next/navigation';
import {
  BellIcon,
  Building2Icon,
  CalculatorIcon,
  CalendarDaysIcon,
  CircleHelpIcon,
  CreditCardIcon,
  FolderIcon,
  IdCardIcon,
  MapPinIcon,
  MegaphoneIcon,
  RouterIcon,
  SendIcon,
  ServerIcon,
  Settings2Icon,
  SlidersHorizontalIcon,
  UserIcon,
  UsersIcon,
  VectorSquareIcon,
  WrenchIcon,
} from 'lucide-react';
import { MenuItem, MenuList } from '@/components/common/MenuItem';
import { Separator } from '@/components/ui/separator';
import { useFleetAccount } from '@/lib/fleet-account';
import { useTranslation } from '@/lib/i18n/provider';
import { useAdministrator, useFeatures, useManager, useRestriction } from '@/lib/permissions';
import { useServer, useUser } from '@/store';

export function SettingsMenu() {
  const t = useTranslation();
  const pathname = usePathname();
  const readonly = useRestriction('readonly');
  const admin = useAdministrator();
  const manager = useManager();
  const features = useFeatures();
  const user = useUser();
  const platformAdmin = useFleetAccount()?.platformAdmin;
  const supportLink = useServer().attributes.support;
  const { billingLink } = user.attributes;
  const accountPath = `/settings/user/${user.id}`;

  /** Matches the list and the pages of its items: /settings/groups and /settings/group/1. */
  const isIn = (section: string) => {
    const path = `/settings/${section}`;
    return pathname === path || pathname === `${path}s` || pathname.startsWith(`${path}/`);
  };

  return (
    <>
      <MenuList>
        <MenuItem
          title={t('sharedPreferences')}
          link="/settings/preferences"
          icon={SlidersHorizontalIcon}
          selected={isIn('preferences')}
        />
        {!readonly && (
          <>
            <MenuItem
              title={t('sharedNotifications')}
              link="/settings/notifications"
              icon={BellIcon}
              selected={isIn('notification')}
            />
            <MenuItem
              title={t('settingsUser')}
              link={accountPath}
              icon={UserIcon}
              selected={pathname === accountPath}
            />
            <MenuItem
              title={t('deviceTitle')}
              link="/settings/devices"
              icon={RouterIcon}
              selected={isIn('device')}
            />
            <MenuItem
              title={t('sharedGeofences')}
              link="/geofences"
              icon={VectorSquareIcon}
              selected={pathname === '/geofences' || isIn('geofence')}
            />
            {!features.disableGroups && (
              <MenuItem
                title={t('settingsGroups')}
                link="/settings/groups"
                icon={FolderIcon}
                selected={isIn('group')}
              />
            )}
            {!features.disableDrivers && (
              <MenuItem
                title={t('sharedDrivers')}
                link="/settings/drivers"
                icon={IdCardIcon}
                selected={isIn('driver')}
              />
            )}
            {!features.disableCalendars && (
              <MenuItem
                title={t('sharedCalendars')}
                link="/settings/calendars"
                icon={CalendarDaysIcon}
                selected={isIn('calendar')}
              />
            )}
            {!features.disableComputedAttributes && (
              <MenuItem
                title={t('sharedComputedAttributes')}
                link="/settings/attributes"
                icon={CalculatorIcon}
                selected={isIn('attribute')}
              />
            )}
            {!features.disableMaintenance && (
              <MenuItem
                title={t('sharedMaintenance')}
                link="/settings/maintenances"
                icon={WrenchIcon}
                selected={isIn('maintenance')}
              />
            )}
            {!features.disableSavedCommands && (
              <MenuItem
                title={t('sharedSavedCommands')}
                link="/settings/commands"
                icon={SendIcon}
                selected={isIn('command')}
              />
            )}
            <MenuItem
              title={t('sharedPoints')}
              link="/points"
              icon={MapPinIcon}
              selected={pathname === '/points' || isIn('point')}
            />
          </>
        )}
        {billingLink && (
          <MenuItem title={t('userBilling')} link={billingLink} icon={CreditCardIcon} />
        )}
        {supportLink && (
          <MenuItem title={t('settingsSupport')} link={supportLink} icon={CircleHelpIcon} />
        )}
      </MenuList>
      <Separator />
      <MenuList>
        <MenuItem
          title={t('settingsProtocols')}
          link="/settings/protocols"
          icon={ServerIcon}
          selected={isIn('protocol')}
        />
        {manager && (
          <MenuItem
            title={t('serverAnnouncement')}
            link="/settings/announcement"
            icon={MegaphoneIcon}
            selected={isIn('announcement')}
          />
        )}
        {admin && (
          <MenuItem
            title={t('settingsServer')}
            link="/settings/server"
            icon={Settings2Icon}
            selected={isIn('server')}
          />
        )}
        {manager && (
          <MenuItem
            title={t('settingsUsers')}
            link="/settings/users"
            icon={UsersIcon}
            selected={isIn('user') && pathname !== accountPath}
          />
        )}
        {platformAdmin && (
          <MenuItem
            title={t('fleetOrganizations')}
            link="/settings/tenants"
            icon={Building2Icon}
            selected={isIn('tenant')}
          />
        )}
      </MenuList>
    </>
  );
}
