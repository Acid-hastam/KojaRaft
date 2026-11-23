import { invoke } from '@tauri-apps/api/core';

export const CURRENT_VERSION = '1.0.0';
export const GITHUB_REPO = 'Acid-hastam/KojaRaft';
export const GITHUB_RELEASES_API = `https://api.github.com/repos/${GITHUB_REPO}/releases/latest`;
export const GITHUB_REPO_URL = `https://github.com/${GITHUB_REPO}`;

export interface UpdateInfo {
  hasUpdate: boolean;
  currentVersion: string;
  latestVersion: string;
  releaseName: string;
  releaseUrl: string;
  downloadUrl: string;
  releaseNotes: string;
  publishedAt: string;
}

/**
 * Compare two semver strings (e.g., "v1.0.1" vs "1.0.0").
 * Returns:
 *   1 if a > b (a is newer)
 *  -1 if a < b (b is newer)
 *   0 if equal
 */
export function compareVersions(a: string, b: string): number {
  const cleanA = a.replace(/^v/i, '').trim();
  const cleanB = b.replace(/^v/i, '').trim();

  const partsA = cleanA.split('.').map((p) => parseInt(p, 10) || 0);
  const partsB = cleanB.split('.').map((p) => parseInt(p, 10) || 0);

  const len = Math.max(partsA.length, partsB.length);
  for (let i = 0; i < len; i++) {
    const valA = partsA[i] || 0;
    const valB = partsB[i] || 0;
    if (valA > valB) return 1;
    if (valA < valB) return -1;
  }
  return 0;
}

/**
 * Fetch the latest release info from GitHub
 */
export async function fetchLatestRelease(): Promise<UpdateInfo> {
  const response = await fetch(GITHUB_RELEASES_API, {
    headers: {
      Accept: 'application/vnd.github.v3+json',
    },
    // Prevent caching for fresh check
    cache: 'no-store',
  });

  if (!response.ok) {
    throw new Error(`GitHub API returned status ${response.status}`);
  }

  const data = await response.json();
  const tagName = data.tag_name || '';
  const cleanTag = tagName.replace(/^v/i, '').trim();
  const hasUpdate = compareVersions(cleanTag, CURRENT_VERSION) > 0;

  // Find direct binary asset if present
  let downloadUrl = data.html_url || `${GITHUB_REPO_URL}/releases/latest`;
  if (Array.isArray(data.assets) && data.assets.length > 0) {
    const exeAsset = data.assets.find((a: any) =>
      a.name?.toLowerCase().endsWith('.exe')
    );
    const zipAsset = data.assets.find((a: any) =>
      a.name?.toLowerCase().endsWith('.zip')
    );
    if (exeAsset?.browser_download_url) {
      downloadUrl = exeAsset.browser_download_url;
    } else if (zipAsset?.browser_download_url) {
      downloadUrl = zipAsset.browser_download_url;
    }
  }

  return {
    hasUpdate,
    currentVersion: CURRENT_VERSION,
    latestVersion: cleanTag || CURRENT_VERSION,
    releaseName: data.name || `Release ${tagName}`,
    releaseUrl: data.html_url || `${GITHUB_REPO_URL}/releases/latest`,
    downloadUrl,
    releaseNotes: data.body || '',
    publishedAt: data.published_at || '',
  };
}

/**
 * Open external URL via Tauri command or browser fallback
 */
export async function openExternalUrl(url: string): Promise<void> {
  try {
    await invoke('open_external_url', { url });
  } catch (err) {
    console.warn('Native open_external_url failed, trying window.open:', err);
    window.open(url, '_blank');
  }
}
