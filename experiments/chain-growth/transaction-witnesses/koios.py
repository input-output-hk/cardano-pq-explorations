"""Koios HTTP helpers shared by the scripts in this folder: a GET with
exponential backoff and the request headers (bearer token from KOIOS_TOKEN
if set). Same code as in ../opcert-rotations/fetch_blocks.py.
"""

import http.client
import os
import sys
import time
import urllib.error
import urllib.request


def get(url, headers, retries=8):
    """GET with exponential backoff on network errors and 5xx/429."""
    req = urllib.request.Request(url, headers=headers)
    for attempt in range(retries):
        try:
            with urllib.request.urlopen(req, timeout=60) as r:
                return r.status, r.read()
        except urllib.error.HTTPError as e:
            if e.code < 500 and e.code != 429:
                sys.exit(f"Koios returned HTTP {e.code} for {url}\n{e.read()[:300]!r}")
            err = e
        except (urllib.error.URLError, TimeoutError, OSError, http.client.HTTPException) as e:
            err = e
        if attempt == retries - 1:
            raise err
        wait = min(120, 3 * 2 ** attempt)
        print(f"  retry {attempt + 1}/{retries - 1} in {wait}s after {type(err).__name__}: {err}",
              flush=True)
        time.sleep(wait)


def koios_headers():
    h = {"Accept": "application/json"}
    token = os.environ.get("KOIOS_TOKEN")
    if token:
        h["Authorization"] = f"Bearer {token}"
    return h
