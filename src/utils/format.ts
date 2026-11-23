export function formatSpeed(bytesPerSec: number): string {
  if (bytesPerSec <= 0) return '0 B/s';
  const units = ['B/s', 'KB/s', 'MB/s', 'GB/s', 'TB/s'];
  const i = Math.floor(Math.log(bytesPerSec) / Math.log(1024));
  const clampedI = Math.min(i, units.length - 1);
  const val = bytesPerSec / Math.pow(1024, clampedI);
  return `${val >= 100 || clampedI === 0 ? val.toFixed(0) : val.toFixed(1)} ${units[clampedI]}`;
}

export function formatBytes(bytes: number): string {
  if (bytes <= 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  const i = Math.floor(Math.log(bytes) / Math.log(1024));
  const clampedI = Math.min(i, units.length - 1);
  const val = bytes / Math.pow(1024, clampedI);
  return `${val >= 100 || clampedI === 0 ? val.toFixed(0) : val.toFixed(2)} ${units[clampedI]}`;
}

export function formatMemory(bytes: number): string {
  if (bytes <= 0) return '0 MB';
  const mb = bytes / (1024 * 1024);
  if (mb >= 1024) {
    return `${(mb / 1024).toFixed(1)} GB`;
  }
  return `${Math.round(mb)} MB`;
}
