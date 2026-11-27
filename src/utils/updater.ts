import { invoke } from '@tauri-apps/api/core';

export const CURRENT_VERSION = '1.2.0';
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
 * Parse core major.minor.patch tuple and optional pre-release tag.
 */
function parseSemver(version: string): { nums: number[]; pre: string } {
  const clean = version.replace(/^v/i, '').trim().split('+')[0];
  const [core, ...preParts] = clean.split('-');
  const nums = core.split('.').map((p) => {
    const n = parseInt(p, 10);
    return Number.isFinite(n) ? n : 0;
  });
  return { nums, pre: preParts.join('-') };
}

/**
 * Compare two semver strings (e.g., "v1.2.1" vs "1.2.0" or "1.2.0-beta.1").
 * Returns:
 *   1 if a > b (a is newer)
 *  -1 if a < b (b is newer)
 *   0 if equal
 */
export function compareVersions(a: string, b: string): number {
  const pa = parseSemver(a);
  const pb = parseSemver(b);

  const len = Math.max(pa.nums.length, pb.nums.length, 3);
  for (let i = 0; i < len; i++) {
    const valA = pa.nums[i] || 0;
    const valB = pb.nums[i] || 0;
    if (valA > valB) return 1;
    if (valA < valB) return -1;
  }

  // Stable release > pre-release with same core version
  if (!pa.pre && pb.pre) return 1;
  if (pa.pre && !pb.pre) return -1;
  if (pa.pre && pb.pre) {
    return pa.pre.localeCompare(pb.pre, undefined, { numeric: true });
  }
  return 0;
}

/**
 * Fetch the latest stable release info from GitHub
 */
export async function fetchLatestRelease(): Promise<UpdateInfo> {
  const controller = new AbortController();
  const timeoutId = window.setTimeout(() => controller.abort(), 8000);

  try {
    const response = await fetch(GITHUB_RELEASES_API, {
      headers: {
        Accept: 'application/vnd.github.v3+json',
      },
      cache: 'no-store',
      signal: controller.signal,
    });

    if (!response.ok) {
      throw new Error(`GitHub API returned status ${response.status}`);
    }

    const data = await response.json();
    const tagName = String(data.tag_name || '');
    const cleanTag = tagName.replace(/^v/i, '').trim();
    const isStable = !data.prerelease && !data.draft;
    const hasUpdate = isStable && Boolean(cleanTag) && compareVersions(cleanTag, CURRENT_VERSION) > 0;

    let downloadUrl = data.html_url || `${GITHUB_REPO_URL}/releases/latest`;
    if (Array.isArray(data.assets) && data.assets.length > 0) {
      const exeAsset = data.assets.find((a: any) =>
        typeof a?.name === 'string' && a.name.toLowerCase().endsWith('.exe')
      );
      const zipAsset = data.assets.find((a: any) =>
        typeof a?.name === 'string' && a.name.toLowerCase().endsWith('.zip')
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
  } finally {
    window.clearTimeout(timeoutId);
  }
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
