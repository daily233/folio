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

import { seekQueue, pack, zoomAt } from "../src/lib/studio.ts";

test("双视频独立合并待解码目标，松手精确定位并取消旧队列", () => {
  class Player extends EventTarget {
    seeking = false;
    writes = [];
    get currentTime() { return this.writes.at(-1)?.[1] ?? 0; }
    set currentTime(t) { this.writes.push(["exact", t]); this.seeking = true; }
    fastSeek(t) { this.writes.push(["fast", t]); this.seeking = true; }
    ready() { this.seeking = false; this.dispatchEvent(new Event("seeked")); }
  }
  const a = new Player(), b = new Player();
  b.fastSeek = undefined;
  const queues = [a,b].map(seekQueue);
  for (const t of [5, 8, 10]) queues.forEach(q => q.move(t));
  a.ready();
  assert.deepEqual(a.writes, [["fast", 5], ["fast", 10]]);
  assert.deepEqual(b.writes, [["exact", 5]]);
  queues.forEach(q => q.finish(12.25));
  a.ready(); b.ready();
  assert.deepEqual(a.writes.at(-1), ["exact", 12.25]);
  assert.deepEqual(b.writes, [["exact", 5], ["exact", 12.25]]);
});

test("缩放上下限保持指针世界坐标，紧密排布不重叠", () => {
  for (const k of [0, 2, 10]) {
    const v = zoomAt({ x: 10, y: -20, k: 2 }, 50, 20, k);
    assert.equal(v.k, Math.min(8, Math.max(.05, k)));
    assert.equal((50 - v.x) / v.k, 20);
    assert.equal((20 - v.y) / v.k, 20);
  }
  const list = pack(Array.from({length: 100}, (_, i) =>
    ({x: 0, y: 0, width: i + 1, height: 101 - i})), -20, -10);
  assert.equal(list.length, 100);
  list.forEach((a,i) => list.slice(i+1).forEach(b =>
    assert.ok(a.x+a.width <= b.x || b.x+b.width <= a.x || a.y+a.height <= b.y)));
});
