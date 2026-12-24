"""Enqueue ready main PRs using only GitHub metadata and trusted main code."""
import json
import os
import subprocess
import sys
from urllib.parse import quote


QUERY = """
query($owner: String!, $name: String!, $endCursor: String) {
  repository(owner: $owner, name: $name) {
    pullRequests(first: 50, after: $endCursor, baseRefName: "main", states: OPEN) {
      pageInfo { hasNextPage endCursor }
      nodes {
        id number headRefOid isDraft mergeable mergeStateStatus reviewDecision
        author { ... on User { login } }
        headRepository { nameWithOwner }
        mergeQueueEntry { state }
        autoMergeRequest { enabledAt }
        commits(last: 1) { nodes { commit { statusCheckRollup { state } } } }
        timelineItems(last: 1, itemTypes: [REMOVED_FROM_MERGE_QUEUE_EVENT]) {
          nodes { ... on RemovedFromMergeQueueEvent { createdAt } }
        }
      }
    }
  }
}
"""

ENQUEUE = """
mutation($id: ID!, $sha: GitObjectID!) {
  enqueuePullRequest(input: {pullRequestId: $id, expectedHeadOid: $sha}) {
    mergeQueueEntry { position }
  }
}
"""


def api(*args, token=None):
    env = dict(os.environ)
    if token:
        env["GH_TOKEN"] = token
    return json.loads(subprocess.check_output(
        ["gh", "api", "--hostname", "github.com", *args], env=env, timeout=30,
    ))


def eligible(repo, pr):
    if (pr["isDraft"] or pr["mergeQueueEntry"] or pr["autoMergeRequest"]
            or (pr["headRepository"] or {}).get("nameWithOwner") != repo
            or pr["mergeable"] != "MERGEABLE" or pr["mergeStateStatus"] != "CLEAN"
            or pr["reviewDecision"] not in (None, "APPROVED")):
        return False
    author = (pr["author"] or {}).get("login")
    checks = pr["commits"]["nodes"][0]["commit"]["statusCheckRollup"]
    if not author or not checks or checks["state"] != "SUCCESS":
        return False
    access = api(f"repos/{repo}/collaborators/{quote(author, safe='')}/permission")
    if access["permission"] not in ("admin", "maintain", "write"):
        return False
    runs = api(f"repos/{repo}/commits/{pr['headRefOid']}/check-runs?check_name=CI%20passed&app_id=15368")
    if not runs["check_runs"]:
        return False
    check = max(runs["check_runs"], key=lambda run: run["id"])
    if check["conclusion"] != "success":
        return False
    # Respect manual removals and failed merge groups until a fresh CI run.
    removals = pr["timelineItems"]["nodes"]
    return not removals or check["started_at"] > removals[-1]["createdAt"]


def main():
    # Only the queue mutation needs a writer identity to trigger merge-group CI.
    token = os.environ.pop("MERGE_QUEUE_TOKEN", "")
    if not token:
        print("Queue entry paused until MERGE_QUEUE_TOKEN is configured.")
        return 0
    repo = "sheepcomputer/SheepLauncher"
    owner, name = repo.split("/")
    pages = api("graphql", "--paginate", "--slurp", "-f", f"query={QUERY}",
                "-f", f"owner={owner}", "-f", f"name={name}")
    failed = False
    for page in pages:
        for pr in page["data"]["repository"]["pullRequests"]["nodes"]:
            try:
                if eligible(repo, pr):
                    api("graphql", "-f", f"query={ENQUEUE}", "-f", f"id={pr['id']}",
                        "-f", f"sha={pr['headRefOid']}", token=token)
                    print(f"Queued #{pr['number']} at {pr['headRefOid']}")
            except subprocess.CalledProcessError:
                print(f"GitHub request failed for #{pr['number']}", file=sys.stderr)
                failed = True
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
