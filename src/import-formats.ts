// Extensions offered by the native project decoder. Containers still require a supported codec.
export const importExtensions = ['wav','wave','flac','mp3','aiff','aif','ogg','oga','caf','m4a'];
export const isAudioPath = (path: string) => importExtensions.includes(path.split('.').at(-1)?.toLowerCase() || '');
