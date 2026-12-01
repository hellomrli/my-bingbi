import { describe, expect, it } from "vitest";
import { applyMarkdownLocally, createLocalEmptyDocument, odocToMarkdownLocally } from "./markdown";

describe("markdown <-> ODoc sync", () => {
  it("parses Chinese official heading levels and preserves long inline-numbered paragraphs", () => {
    const sample = `# 关于开展电动自行车充停设施补建的工作方案

为深入落实上级部署，制定本方案。

**一、工作目标**

到今年年底，新增集中充停点位【待补：数量】个。

（一）摸清底数，建好台账。

1．开展全域拉网式排查。以住宅小区和城中村为重点，逐小区逐楼栋核清电动自行车保有量、现有充电端口数量以及集中停放场所的面积和消防设施配置状况。`;

    const base = createLocalEmptyDocument();
    const doc = applyMarkdownLocally(base, sample);

    expect(doc.body.title.text).toBe("关于开展电动自行车充停设施补建的工作方案");
    expect(doc.body.blocks[1]).toMatchObject({ type: "heading", level: "l1", content: "工作目标" });
    expect(doc.body.blocks[3]).toMatchObject({ type: "heading", level: "l2", content: "摸清底数，建好台账。" });
    expect(doc.body.blocks[4]).toMatchObject({ type: "paragraph" });

    const roundTripped = odocToMarkdownLocally(doc);
    expect(roundTripped).toContain("一、工作目标");
    expect(roundTripped).toContain("（一）摸清底数，建好台账。");
    expect(roundTripped).toContain("1．开展全域拉网式排查。");
  });
});
