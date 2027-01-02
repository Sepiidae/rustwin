#!/usr/bin/env python3
"""Post a release announcement to the project's WordPress site.

    announce.py v0.4.0 notes.md

Environment:
  WP_URL            site, e.g. https://www.sepiidae.com
  WP_USER           WordPress user that posts
  WP_APP_PASSWORD   that user's application password (Users -> Profile -> Application Passwords)
  WP_CATEGORY       category slug for the post (default: software; created if missing)
  WP_STATUS         publish (default) or draft
  GITHUB_REPOSITORY owner/name (set by GitHub Actions)

It uses the REST API with an application password, so the web server must pass the
Authorization header to PHP (on Apache: SetEnvIf Authorization "(.*)" HTTP_AUTHORIZATION=$1
in .htaccess). The release notes are rendered to HTML with GitHub's markdown API (gh).
Running it again for the same tag does nothing: the post's slug is checked first.
"""
import base64
import json
import os
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

# (label, asset name with {tag} for the release tag)
ASSETS = [
    ("Windows installer (x64)", "rustwin-{tag}-windows-x64.msi"),
    ("Windows installer (Arm64)", "rustwin-{tag}-windows-arm64.msi"),
    ("macOS installer (Apple silicon and Intel)", "rustwin-{tag}-macos.pkg"),
]


def api(method, path, body=None, tries=6):
    """Call the WordPress REST API with the application password.

    Server errors (5xx), timeouts and dropped connections are retried with a
    growing pause; other HTTP errors stop at once."""
    site = os.environ["WP_URL"].rstrip("/")
    auth = base64.b64encode(f"{os.environ['WP_USER']}:{os.environ['WP_APP_PASSWORD']}".encode()).decode()
    data = json.dumps(body).encode() if body is not None else None
    for i in range(tries):
        req = urllib.request.Request(f"{site}/wp-json/wp/v2/{path}", data=data, method=method,
                                     headers={"Authorization": "Basic " + auth, "Content-Type": "application/json"})
        try:
            with urllib.request.urlopen(req, timeout=60) as f:
                return json.load(f)
        except urllib.error.HTTPError as e:
            if e.code < 500 or i == tries - 1:
                raise SystemExit(f"{method} {path}: HTTP {e.code}: {e.read()[:300].decode(errors='replace')}")
            print(f"{method} {path}: HTTP {e.code}, retrying", file=sys.stderr)
        except (urllib.error.URLError, TimeoutError, ConnectionError) as e:
            # HTTPError is a URLError too, but it is handled above.
            if i == tries - 1:
                raise SystemExit(f"{method} {path}: {getattr(e, 'reason', e)}")
            print(f"{method} {path}: {getattr(e, 'reason', e)}, retrying", file=sys.stderr)
        time.sleep(20 * (i + 1))


def render_markdown(text, repo):
    if not text.strip():
        return ""
    r = subprocess.run(
        ["gh", "api", "markdown", "-f", f"text={text}", "-f", "mode=gfm", "-f", f"context={repo}"],
        capture_output=True, text=True,
    )
    if r.returncode != 0:
        # Fall back to the plain text, escaped.
        from html import escape
        return "<pre>" + escape(text) + "</pre>"
    return r.stdout


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    tag = sys.argv[1]
    notes = open(sys.argv[2], encoding="utf-8").read() if len(sys.argv) > 2 and os.path.exists(sys.argv[2]) else ""
    site = os.environ["WP_URL"].rstrip("/")
    cat_slug = os.environ.get("WP_CATEGORY", "software")
    status = os.environ.get("WP_STATUS", "publish")
    repo = os.environ.get("GITHUB_REPOSITORY", "Sepiidae/rustwin")
    version = tag.lstrip("v")
    slug = "rustwin-" + version.replace(".", "-")
    rel = f"https://github.com/{repo}/releases/tag/{tag}"
    dl = f"https://github.com/{repo}/releases/download/{tag}"
    q = urllib.parse.quote

    existing = api("GET", f"posts?slug={q(slug)}&status=publish,future,draft,pending,private&context=edit&_fields=id,status")
    if existing:
        print(f"already announced ({existing[0]['status']}): {slug}")
        return

    cats = api("GET", f"categories?slug={q(cat_slug)}&_fields=id")
    cat = cats[0]["id"] if cats else api("POST", "categories", {"name": cat_slug.title(), "slug": cat_slug})["id"]

    # The screenshot uploaded for rustwin, if there is one.
    media = api("GET", "media?search=rustwin-hero&_fields=id")
    thumb = media[0]["id"] if media else None

    links = "".join(f'<li><a href="{dl}/{f.format(tag=tag)}">{label}</a></li>' for label, f in ASSETS)
    content = f"""<!-- wp:paragraph -->
<p><strong>rustwin {version}</strong> is out. rustwin is a fast, free and open-source replacement for the Windows shell, written in Rust: a Windows 7–style start menu and taskbar, Explorer, Task Manager and Disk Usage analyser. On macOS the same apps work as a quick launcher, a dock that shows minimized windows, a second file manager, a process viewer and a disk space map.</p>
<!-- /wp:paragraph -->

<!-- wp:heading -->
<h2 class="wp-block-heading">What's new</h2>
<!-- /wp:heading -->

<!-- wp:html -->
{render_markdown(notes, repo)}
<!-- /wp:html -->

<!-- wp:heading -->
<h2 class="wp-block-heading">Download</h2>
<!-- /wp:heading -->

<!-- wp:list -->
<ul class="wp-block-list">{links}</ul>
<!-- /wp:list -->

<!-- wp:paragraph -->
<p>Zip files without the installer, checksums and the source are on the <a href="{rel}">GitHub release page</a>.</p>
<!-- /wp:paragraph -->

<!-- wp:paragraph -->
<p>Enjoying rustwin? You can support it through <a href="https://github.com/sponsors/{repo.split('/')[0]}">GitHub Sponsors</a>.</p>
<!-- /wp:paragraph -->
"""
    post = {
        "status": status,
        "title": f"rustwin {version} released",
        "slug": slug,
        "content": content,
        "excerpt": f"rustwin {version}, the fast open-source Windows 7–style shell, Explorer and Task Manager written in Rust, is out.",
        "categories": [cat],
        "comment_status": "closed",
    }
    if thumb:
        post["featured_media"] = thumb
    pid = api("POST", "posts", post)["id"]
    print(f"posted {status}: {site}/?p={pid}")


if __name__ == "__main__":
    main()
