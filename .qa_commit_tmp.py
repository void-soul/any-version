import json
import re
import subprocess
import sys

TOOL = "E:/pro/skill/qa-log/scripts/qa_tool.py"
GEN = "E:/pro/skill/qa-log/scripts/gen_commit_msg.py"
CWD = "E:/pro/my/any-version"


def run(cmd, payload=None):
    proc = subprocess.run(
        cmd,
        input=json.dumps(payload, ensure_ascii=False) if payload is not None else None,
        encoding="utf-8",
        cwd=CWD,
        capture_output=True,
        text=True,
    )
    if proc.stdout.strip():
        print(proc.stdout.strip()[:800])
    if proc.stderr.strip():
        print("STDERR:", proc.stderr.strip()[:800])
    print("   exit", proc.returncode)
    return proc


# ── 1) 补记 Q-0729（积压改动统一追溯入口） ──
proc = run(
    [sys.executable, TOOL, "append", "--json"],
    {
        "category": "Refactor",
        "question": "工作区存在一批此前未登记 QA 的积压改动（代理 SSE/渠道救援/非聊天模型/system 转 user/stream_options 拆分、"
        "buddy 刷新保活与凭据 CAS、手动签到与成长连签领取、会话删除 fail-closed 与自动化过滤、切号真机探针），"
        "提交时缺少 QA 追溯 ID。",
    },
)
qid = re.search(r"Q-\d{4}", proc.stdout or "")
if not qid:
    print("!! append 失败，停止")
    sys.exit(1)
qid = qid.group(0)
print("new qid:", qid)

run(
    [sys.executable, TOOL, "update", qid, "--json"],
    {
        "root_cause": "这些改动在之前的会话里完成并留在工作区，但没有写入 qa.db（当时只改了代码与技能文档），"
        "因此 git 提交时没有可追溯的 QA ID；qa-log 规则要求 commit message 必须带 #Q-XXXX 且由 gen_commit_msg.py 生成。",
        "solution": "1. 补记本条作为这批积压改动的统一追溯入口。\n"
        "2. 按功能域分 4 个 commit 提交：代理（src-tauri/src/proxy/**）、刷新保活与 2API 凭据、签到与成长领取、会话删除守卫与切号探针；message 均带 #"
        + qid
        + "。\n"
        "3. 只 git add git status 列出的具体文件，未使用 git add -A；不 push。\n"
        "4. 这批改动在本轮之前已完成，本轮未重新编译验证（沙箱挡 cargo/tsc）。",
        "files": "| File | Change |\n|------|--------|\n"
        "| **src-tauri/src/proxy/**（含 6 个新模块） | SSE 解析拆分、渠道救援、非聊天模型、system 转 user、stream_options |\n"
        "| **src-tauri/src/commands/buddy/api/** + **store/** | 刷新并发/合并/续期拆分、每日保活、凭据 CAS |\n"
        "| **src-tauri/src/commands/buddy/twoapi/** | headers、keepalive_window、real_machine_probe 等拆分 |\n"
        "| **src-tauri/src/commands/buddy/sessions/** + **session_transfer/** | 删除快照与 fail-closed、自动化过滤、merge 韧性、真机探针 |\n"
        "| **src/components/buddy/** | 手动签到动作与成长连签领取 UI |\n",
        "status": "已解决待验证",
    },
)

# ── 2) 分批提交 ──
BATCHES = [
    (
        ["src-tauri/src/commands/buddy/twoapi/atrest/official_exe.rs",
         "src-tauri/src/commands/buddy/twoapi/atrest.rs"],
        "fix", "Q-0719",
        "Resolve official Electron executable under versions dir for at-rest key",
    ),
    (
        ["src-tauri/src/commands/buddy/session_transfer/codebuddy.rs",
         "src-tauri/src/commands/buddy/session_transfer/codebuddy/catalog_ownership.rs",
         "src-tauri/src/commands/buddy/session_transfer/codebuddy/database.rs",
         "src-tauri/src/commands/buddy/session_transfer/codebuddy/transfer.rs",
         "src-tauri/src/commands/buddy/session_transfer/codebuddy/shared_storage.rs",
         "src-tauri/src/commands/buddy/session_transfer/codebuddy/parallel_copy.rs",
         "src-tauri/src/commands/buddy/session_transfer/codebuddy/tests/database.rs"],
        "fix", "Q-0720+Q-0725+Q-0726",
        "Converge CodeBuddy catalog ownership, carry pins and bound copy concurrency",
    ),
    (
        ["src-tauri/src/commands/ai/aggregate.rs",
         "src-tauri/src/commands/ai/aggregate/forward.rs",
         "src-tauri/src/commands/ai/aggregate/upstream_response.rs",
         "src-tauri/src/commands/ai/aggregate/stream_usage.rs"],
        "fix", "Q-0721",
        "Inject stream_options.include_usage with rejection fallback",
    ),
    (
        ["src-tauri/src/commands/buddy/api.rs",
         "src-tauri/src/commands/buddy/api/quota.rs",
         "src-tauri/src/commands/buddy/api/checkin.rs",
         "src-tauri/src/commands/buddy/api/checkin_paths.rs",
         "src-tauri/src/commands/buddy/api/oauth.rs",
         "src-tauri/src/commands/buddy/api/refresh.rs",
         "src-tauri/src/commands/buddy/twoapi/outbound_ua.rs"],
        "fix", "Q-0722",
        "Align buddy outbound User-Agent per domain",
    ),
    (
        ["src-tauri/src/commands/buddy/session_commands.rs",
         "src-tauri/src/commands/buddy/sessions/deletion.rs",
         "src-tauri/src/commands/buddy/sessions/workbuddy_deletion.rs",
         "src-tauri/src/commands/buddy/sessions/delete_backup_token.rs",
         "src/components/buddy/BuddySessionDeleteDialog.tsx",
         "src/components/buddy/useBuddySessions.tsx",
         "src/i18n/locales/zh/translation.json",
         "src/i18n/locales/en/translation.json"],
        "feat", "Q-0723",
        "Add HMAC backup-failure token for session deletion",
    ),
    (
        ["src-tauri/src/commands/buddy/session_transfer/workbuddy/database.rs",
         "src-tauri/src/commands/buddy/session_transfer/workbuddy/database_space_tests.rs"],
        "fix", "Q-0724",
        "Rebind WorkBuddy sessions.space_id to target account space",
    ),
]

# 积压改动：按功能域分组
status = subprocess.run(
    ["git", "status", "--porcelain"], cwd=CWD, capture_output=True, text=True
).stdout.splitlines()
all_paths = [line[3:].strip() for line in status if line[3:].strip()]
assigned = {p for batch, *_ in BATCHES for p in batch}
backlog = [p for p in all_paths if p not in assigned and p != "qa.db"]

proxy = [p for p in backlog if p.startswith("src-tauri/src/proxy/")]
refresh = [
    p for p in backlog
    if p in {
        "src-tauri/src/commands/buddy/api/refresh_concurrency.rs",
        "src-tauri/src/commands/buddy/api/refresh_merge.rs",
        "src-tauri/src/commands/buddy/api/refresh_renewal.rs",
        "src-tauri/src/commands/buddy/api/token_keepalive.rs",
        "src-tauri/src/commands/buddy/api/tests.rs",
        "src-tauri/src/commands/buddy/store.rs",
        "src-tauri/src/commands/buddy/store/refresh_cas.rs",
        "src-tauri/src/commands/buddy/twoapi/refresh.rs",
        "src-tauri/src/commands/buddy/twoapi/credentials.rs",
        "src-tauri/src/commands/buddy/twoapi/mod.rs",
        "src-tauri/src/commands/buddy/twoapi/headers.rs",
        "src-tauri/src/commands/buddy/twoapi/keepalive_window.rs",
        "src-tauri/src/commands/buddy/usage_commands.rs",
    }
]
checkin = [
    p for p in backlog
    if p in {
        "src-tauri/src/commands/buddy/auto_checkin/cycle.rs",
        "src-tauri/src/commands/buddy/auto_travel/cycle.rs",
        "src-tauri/src/commands/buddy/api/travel.rs",
        "src-tauri/src/commands/buddy/growth_streak_claim.rs",
        "src/components/buddy/BuddyAccountUsageDialog.tsx",
        "src/components/buddy/useBuddyCheckin.tsx",
        "src/components/buddy/BuddyManualCheckinParts.tsx",
        "src/components/buddy/useBuddyManualActions.tsx",
    }
]
rest = [p for p in backlog if p not in set(proxy) | set(refresh) | set(checkin)]

BATCHES += [
    (proxy, "refactor", qid, "Split proxy SSE, channel rescue and stream options helpers"),
    (refresh, "refactor", qid, "Split buddy token refresh, keepalive and credential CAS helpers"),
    (checkin, "feat", qid, "Add manual checkin actions and growth streak claim"),
    (rest, "refactor", qid, "Split session deletion guards, automation filter and switch probes"),
]

for files, ctype, cid, desc in BATCHES:
    print("\n=== batch", cid, ctype, desc, "files:", len(files))
    if not files:
        print("   (empty, skipped)")
        continue
    add = subprocess.run(["git", "add", "--"] + files, cwd=CWD, capture_output=True, text=True)
    if add.returncode != 0:
        print("!! git add 失败:", add.stderr[:500])
        sys.exit(1)
    gen = subprocess.run(
        [sys.executable, GEN, "--type", ctype, "--id", cid, "--desc", desc],
        cwd=CWD, capture_output=True, text=True,
    )
    msg = gen.stdout.strip()
    print("   message:", msg)
    if not msg or any(ord(ch) > 127 for ch in msg):
        print("!! 生成的 message 非法（空或含非 ASCII），停止")
        sys.exit(1)
    commit = subprocess.run(["git", "commit", "-m", msg], cwd=CWD, capture_output=True, text=True)
    print(commit.stdout.strip()[:600])
    if commit.returncode != 0:
        print("!! commit 失败:", commit.stderr[:600])
        sys.exit(1)

# ── 3) qa.db 记录最后单独提交 ──
print("\n=== batch docs qa.db")
subprocess.run(["git", "add", "--", "qa.db"], cwd=CWD, capture_output=True, text=True)
gen = subprocess.run(
    [sys.executable, GEN, "--type", "docs", "--id", "Q-0719-" + qid,
     "--desc", "Record QA entries for buddy backlog and token questions"],
    cwd=CWD, capture_output=True, text=True,
)
msg = gen.stdout.strip()
print("   message:", msg)
commit = subprocess.run(["git", "commit", "-m", msg], cwd=CWD, capture_output=True, text=True)
print(commit.stdout.strip()[:600])
if commit.returncode != 0:
    print("!! commit 失败:", commit.stderr[:600])
    sys.exit(1)
