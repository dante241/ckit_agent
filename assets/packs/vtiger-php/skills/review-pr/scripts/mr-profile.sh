#!/usr/bin/env bash
# Size + risk profile of one GitLab MR, and the review tier it needs (S / M / L / XL).
# Usage (from the vtiger repo root): bash <skill dir>/scripts/mr-profile.sh <MR_IID> [TARGET_BRANCH=master]
# Reads the diff of refs/merge-requests/<MR>/head against its merge base with origin/<TARGET>; fetches both, writes nothing.
# BASE=<sha> overrides the base (e.g. diff_refs.base_sha of an already merged MR).
# Output: per-file table, risk categories with the files that trigger them, last line "TIER: <S|M|L|XL> (<why>)".
set -uo pipefail

MR="${1:?usage: mr-profile.sh <MR_IID> [TARGET_BRANCH]}"
TARGET="${2:-master}"
MR_REF="refs/remotes/mr/${MR}"
cd "$(git rev-parse --show-toplevel)" || exit 2
git fetch -q origin "$TARGET" "+refs/merge-requests/${MR}/head:${MR_REF}" || { echo "TIER: ? (git fetch failed)"; exit 2; }
RANGE="${BASE:-origin/${TARGET}}...${MR_REF}"

git diff -U0 --no-color --no-renames "$RANGE" | awk -v numstat="$(git diff --numstat --no-renames "$RANGE")" '
function light(f) {
	# Text-only, generated or binary paths (ionCube builds *.php7.php/*.php8.php): counted, never drive the tier
	return f ~ /^languages\// || f ~ /\.md$/ || f ~ /^docs\// || f ~ /phpstan-baseline/ || f ~ /\.min\.(js|css)$/ || f ~ /\.lock$/ || f ~ /^(composer|package)\.json$/ || f ~ /\.php[78]\.php$/ || f ~ /\.(png|jpe?g|gif|svg|ico|woff2?|ttf)$/
}
function module(f,   m) {
	if (match(f, /^(layouts\/v7\/)?modules\/(Settings\/)?[A-Za-z0-9_]+/)) { m = substr(f, RSTART, RLENGTH); sub(/^layouts\/v7\//, "", m); return m }
	if (match(f, /^domains\/[A-Za-z0-9_]+/)) return substr(f, RSTART, RLENGTH)
	return ""
}
function hit(cat, f) { if (!((cat SUBSEP f) in seen)) { seen[cat SUBSEP f] = 1; files[cat] = files[cat] " " f } }
function pathrisk(f) {
	if (f ~ /\/actions\/|^include\/(Webhooks|EntryPoints|Webservice)\/|^api\//) hit("entry", f)
	if (f ~ /^modules\/CPMigration\/migrations\/|BlocksAndFieldsRegister/) hit("schema", f)
	if (f ~ /\/handlers\/|HandlersRegister|^cron\/|\/crons\/|CPQueue\/Jobs\//) hit("events", f)
	if (f ~ /^modules\/(Invoice|SalesOrder|Quotes|PurchaseOrder|Inventory)\//) hit("money", f)
	if (f ~ /^domains\//) hit("domain", f)
}
BEGIN {
	n = split(numstat, rows, "\n")
	for (i = 1; i <= n; i++) {
		split(rows[i], c, "\t"); if (c[3] == "") continue
		f = c[3]
		a = (c[1] == "-") ? 0 : c[1]; d = (c[2] == "-") ? 0 : c[2]
		printf "%5d %5d  %s%s\n", a, d, f, light(f) ? "  (light)" : ""
		if (light(f)) { lightLines += a + d; lightFiles++; continue }
		codeLines += a + d; codeFiles++; pathrisk(f)
		m = module(f); if (m != "" && !(m in mods)) { mods[m] = 1; nmods++ }
	}
}
/^\+\+\+ / { cur = substr($0, 7); next }
/^\+/ && cur != "" && !light(cur) {
	l = substr($0, 2)
	if (l ~ /pquery\(|->query\(|(SELECT|UPDATE|INSERT INTO|DELETE FROM) /) hit("sql", cur)
	if (l ~ /\$request->get(Raw)?\(|\$_(GET|POST|REQUEST|COOKIE)\[/) hit("input", cur)
	if (l ~ /checkPermission|isAdminUser|validateWriteAccess|Users_Privileges|isPermitted\(/) hit("authz", cur)
	if (l ~ /\$_FILES|move_uploaded_file|unlink\(|file_put_contents\(|fopen\(/) hit("file", cur)
	if (l ~ /curl_|GuzzleHttp|->(post|get|request)\([^)]*https?:|stream_context_create/) hit("external", cur)
	if (l ~ /\.html\(|v-html|nofilter|innerHTML/) hit("xss", cur)
}
END {
	printf "\ncode: %d lines / %d files | light: %d lines / %d files | modules: %d\n", codeLines, codeFiles, lightLines, lightFiles, nmods
	split("schema events authz file money sql input entry external xss domain", order, " ")
	for (i = 1; i <= 11; i++) {
		k = order[i]; if (!(k in files)) continue
		risks++; if (k ~ /^(schema|events|authz|file|money)$/) high++
		printf "risk %-8s%s\n", k, files[k]
	}
	codeLines += 0; codeFiles += 0; nmods += 0; risks += 0; high += 0
	if (codeFiles + lightFiles == 0)                                       { t = "?"; why = "empty diff — wrong base or already merged; set BASE=" }
	else if (codeLines <= 30 && codeFiles <= 2)                            { t = "S"; why = codeLines " code lines, " codeFiles " files — tiny, main reads all of it" }
	else if (codeLines > 1500)                                             { t = "XL"; why = codeLines " code lines" }
	else if (codeLines > 400 || codeFiles > 15 || nmods >= 3 || high >= 2) { t = "L"; why = codeLines " code lines, " codeFiles " files, " nmods " modules, " high " high-risk" }
	else if (codeLines <= 60 && codeFiles <= 4 && high == 0 && risks <= 1) { t = "S"; why = codeLines " code lines, " risks " risk" }
	else                                                                   { t = "M"; why = codeLines " code lines, " risks " risks (" high " high)" }
	printf "TIER: %s (%s)\n", t, why
}'
