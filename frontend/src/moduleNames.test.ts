import { expect, it } from 'vitest';

// macOS and Windows find files case-insensitively, so `./DetailLayer` can resolve to
// `detailLayer.ts` there and the iPhone build fails while Linux builds pass.
it('names no two modules of a folder alike but for their case', () => {
  const modules = Object.keys(import.meta.glob('./**/*.{ts,tsx}')).map((path) =>
    path.replace(/\.tsx?$/, '')
  );
  const seen = new Map<string, string>();
  const clashes: string[] = [];
  for (const module of modules) {
    const other = seen.get(module.toLowerCase());
    if (other && other !== module) clashes.push(`${other} / ${module}`);
    seen.set(module.toLowerCase(), module);
  }
  expect(clashes).toEqual([]);
});

it('keeps shared components and helpers in Lu’s Design', () => {
  const sources = import.meta.glob<string>('./**/*.{ts,tsx}', {
    eager: true,
    query: '?raw',
    import: 'default'
  });
  // Keep the migration boundary even if the last direct import disappears.
  const restored = import.meta.glob([
    './app.css',
    './components/{FoldedBox,HelpPopover,MarqueeText,ThumbnailMotion}.{ts,tsx}',
    './components/{WavyProgress,confirm-dialog}.{ts,tsx}',
    './components/icons/{AubergineIcon,EyeToggleIcon}.{ts,tsx}',
    './features/app-lock/{CodeSheet,UnlockForm}.{ts,tsx}',
    './features/app-update/{ReleaseNotes,UpdateStatus}.{ts,tsx}',
    './features/booru-sites/{BooruSiteCredentialForm,SiteAccessBadges,SiteSuggestions}.{ts,tsx}',
    './features/duplicates/{DuplicatesView,ThumbnailMatching}.{ts,tsx}',
    './features/explore/{ExploreCard,ExploreCardActions,ExploreComments,ExploreFeedGrid}.{ts,tsx}',
    './features/explore/{ExploreVideo,PopularPeriodNote,RemoteImage,exploreCardMedia}.{ts,tsx}',
    './features/explore/{exploreMedia,explorePostDetails,useCardVisibility}.{ts,tsx}',
    './features/favorites-source/SourceFavoritesSettings.{ts,tsx}',
    './features/file-detail/{DetailSections,MarkdownText,MoreActionsPanel,OriginalMedia}.{ts,tsx}',
    './features/file-detail/{PhoneActions,RelatedPostsSection,SourceTextSection,SourcesDialog}.{ts,tsx}',
    './features/file-detail/{StarControls,TagCategorySelect,VideoPlayer,useDoubleTapFullscreen}.{ts,tsx}',
    './features/file-detail/{FileTagsSection,mediaZoom,useMediaZoom,videoLoop}.{ts,tsx}',
    './features/library/{CardVideo,EmptyGallery,GalleryCard,GalleryQuickActions}.{ts,tsx}',
    './features/library/{GallerySourceIcon,TagSearchInput,galleryDuplicateStacks,gallerySourceIcons}.{ts,tsx}',
    './features/library/{masonry,tagInputTokens}.{ts,tsx}',
    './features/pools/PoolTile.{ts,tsx}',
    './features/selection/{SelectionBar,SelectionLayer,TagPromptDialog}.{ts,tsx}',
    './features/settings/{BestQualityProgress,EditableList,OriginalsSettings,ReportIssueSettings}.{ts,tsx}',
    './features/settings/{SettingsLoadGate,SettingsSubpage,TrashSettings}.{ts,tsx}',
    './features/shell/{FeatureUnavailable,LibraryRepairNotice,OfflineChip,OfflineNotice}.{ts,tsx}',
    './features/shell/SearchPanel.{ts,tsx}',
    './lib/{accents,edgeSwipeBack,fingerOpening,freezePictures}.{ts,tsx}',
    './lib/{platform,scrollSidewaysOnWheel,utils,viewTransitions}.{ts,tsx}',
    './stores/appMenuStore.{ts,tsx}'
  ]);
  const copies = new Set(Object.keys(restored));
  for (const [path, source] of Object.entries(sources)) {
    if (path.startsWith('./components/ui/') && !path.includes('.test.')) copies.add(path);
    for (const [, helper, name] of source.matchAll(/from ['"]lus-design\/(helpers\/)?([^'"]+)['"]/g)) {
      const local = `./${name}.${helper ? 'ts' : 'tsx'}`;
      if (local in sources) copies.add(local);
    }
  }
  expect([...copies]).toEqual([]);
});
