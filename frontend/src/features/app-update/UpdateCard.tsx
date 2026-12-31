import { ControlledUpdateCard } from 'lus-design/features/app-update/ControlledUpdateCard';

import { useUpdateControls } from '@/hooks/appUpdate';

export function UpdateCard(props: { place: 'menu' | 'page' }) {
  return <ControlledUpdateCard {...props} {...useUpdateControls()} />;
}
