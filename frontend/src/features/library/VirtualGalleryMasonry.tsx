import {
  ControlledVirtualGalleryMasonry,
  type GalleryMasonryProps,
  useGalleryMasonry
} from 'lus-design/features/library/ControlledVirtualGalleryMasonry';

import { useGalleryAnchor } from './useGalleryAnchor';

export function VirtualGalleryMasonry({
  openFileId = null,
  location,
  filesLocation,
  hasMore = false,
  onLoadMore,
  ...props
}: GalleryMasonryProps & {
  openFileId?: string | null;
  location?: string;
  filesLocation?: string;
  hasMore?: boolean;
  onLoadMore?: () => void;
}) {
  const layout = useGalleryMasonry(props);
  useGalleryAnchor({ ...layout.anchor, openFileId, location, filesLocation, hasMore, onLoadMore });
  return <ControlledVirtualGalleryMasonry {...props} layout={layout} />;
}
