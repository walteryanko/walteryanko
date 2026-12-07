import Fuse from 'fuse.js';
import type {Track} from './types';

export function indexTracks(tracks: Track[]) {
  return new Fuse(tracks, {keys:['name'], ignoreDiacritics:true, ignoreLocation:true, threshold:0.32});
}
export function matchingTracks(tracks: Track[], query: string, index: Fuse<Track>) {
  const term = query.trim();
  if (!term) return tracks;
  const matches = new Set(index.search(term).map(result => result.item.id));
  // Track order is musical and stays stable while filtering.
  return tracks.filter(track => matches.has(track.id));
}
