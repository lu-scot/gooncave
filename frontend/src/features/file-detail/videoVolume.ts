const volumeKey = 'imagesearch.videoVolume';
const mutedKey = 'imagesearch.videoMuted';

export type VideoSound = { volume: number; muted: boolean };
export type SavedVideoSound = Partial<VideoSound>;

const listeners = new Set<(sound: VideoSound) => void>();

const savedVolume = (raw: string | null): number | undefined => {
  if (raw === null || raw.trim() === '') return undefined;
  const volume = Number(raw);
  return Number.isFinite(volume) && volume >= 0 && volume <= 1 ? volume : undefined;
};

export const subscribeVideoSound = (listener: (sound: VideoSound) => void) => {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
};

export const readSavedVideoSound = (): SavedVideoSound | undefined => {
  if (typeof window === 'undefined') return undefined;
  try {
    const rawVolume = window.localStorage.getItem(volumeKey);
    const rawMuted = window.localStorage.getItem(mutedKey);
    const volume = savedVolume(rawVolume);
    const sound: SavedVideoSound = {};
    if (volume !== undefined) sound.volume = volume;
    if (rawMuted === '1' || rawMuted === '0') sound.muted = rawMuted === '1';
    return Object.keys(sound).length ? sound : undefined;
  } catch {
    return undefined;
  }
};

const fullVolume: VideoSound = { volume: 1, muted: false };

/**
 * `Number(null)` and `Number('')` are both 0, so an absent key would read as
 * "muted" rather than "never set". Reject those before parsing.
 */
export const parseVideoVolume = (raw: string | null): number => savedVolume(raw) ?? 1;

/**
 * Volume and mute are stored together because they are one setting to the
 * person using the player. A zero slider value and an explicit mute both
 * silence playback, and the next video should preserve the same controls.
 *
 * Both sides swallow storage failures. Reading `window.localStorage` throws
 * SecurityError when the browser is set to block site data, and `setItem`
 * throws QuotaExceededError when the origin is full — neither is worth
 * failing a video over, and the caller has no recovery to offer beyond
 * "the level is not remembered this time".
 */
export const readVideoSound = (): VideoSound => {
  if (typeof window === 'undefined') return fullVolume;
  try {
    return {
      volume: parseVideoVolume(window.localStorage.getItem(volumeKey)),
      muted: window.localStorage.getItem(mutedKey) === '1'
    };
  } catch {
    return fullVolume;
  }
};

/** Returns false when the sound could not be persisted. */
export const writeVideoSound = ({ volume, muted }: VideoSound): boolean => {
  if (typeof window === 'undefined') return false;
  try {
    window.localStorage.setItem(volumeKey, String(volume));
    window.localStorage.setItem(mutedKey, muted ? '1' : '0');
  } catch {
    return false;
  }
  listeners.forEach((listener) => listener({ volume, muted }));
  return true;
};
