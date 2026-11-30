import type { Episode } from "./api";

export type PlaybackMode = "audio" | "video";
export type PlaybackEpisode = Episode & { audioOnlyVideoId?: string };

export function canPlayEpisodeAudio(ep: Episode, saved: boolean, allowYouTubeAudio: boolean): boolean {
  return !!(ep.audioUrl || saved || (ep.videoId && allowYouTubeAudio));
}

/** Change only the runtime player input, not the episode record or the global preference. */
export function episodeForPlayback(ep: Episode, mode: PlaybackMode, saved: boolean, allowYouTubeAudio: boolean): PlaybackEpisode {
  if (!ep.videoId || mode === "video" || !canPlayEpisodeAudio(ep, saved, allowYouTubeAudio)) return ep;
  return {
    ...ep,
    videoId: undefined,
    // Keep the id as a fallback even with a downloaded copy, in case the cache is removed.
    audioOnlyVideoId: allowYouTubeAudio ? ep.videoId : undefined,
  };
}
