import test from "node:test";
import assert from "node:assert/strict";
import { matchesAssetSearch, matchesPinyinText as matches, matchesPinyinFields } from "../src/lib/pinyinSearch.ts";

for (const [text, queries] of [
  ["风景摄影_01.png", ["fj", "FJSY", "fjsy01", "fengjing", "png", " fj  png "]],
  ["重命名", ["cmm", "zmm", "chongmingming"]],
  ["音乐", ["yy", "yl", "yinyue"]],
  ["2026封面Design.psd", ["2026fm", "fmdesign", "fm", "design"]],
  ["删除", ["sc"]], ["新建文件夹", ["xj"]], ["导入文件", ["dr"]], ["设封面", ["fm"]],
]) test(text, () => {
  for (const query of queries) assert.ok(matches(text, query), query);
});

test("跨字段 AND、快捷键与空查询", () => {
  const fields = ["影视/项目", "封面", "Ctrl+R"];
  assert.ok(matchesPinyinFields(fields, "ys 封面 ctrl+r"));
  assert.ok(matchesPinyinFields([], "  "));
  assert.equal(matchesPinyinFields(fields, "ys png"), false);
});
test("长多音字文本", () => {
  const text = "重乐".repeat(2000);
  assert.ok(matches(text, "zycl".repeat(100)));
  assert.equal(matches(text, "xyz"), false);
});

for (const query of ["封面", "fm", "#封面", "#FM", "#fengmian", "#fm #深色", "#fm png", "#fm 海报", "#4k", "#zhongmingming"]) {
  test("素材检索 " + query, () => {
    assert.ok(matchesAssetSearch(["海报", "png"], ["封面", "深色", "4K", "重命名"], query));
  });
}
test("标签限定字段、完整匹配与联合条件", () => {
  for (const query of ["#封面", "#fm", "#设计 #深色", "#设计 jpg"]) {
    assert.equal(matchesAssetSearch(["封面.png", "深色"], ["封面图", "设计"], query), false);
  }
});
