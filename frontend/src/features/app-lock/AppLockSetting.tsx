import { ControlledAppLockSetting } from 'lus-design/features/app-lock/ControlledAppLockSetting';

import { lockControls, useAppLockStore } from './appLock';

export function AppLockSetting() {
  return <ControlledAppLockSetting controls={lockControls(useAppLockStore())} />;
}
