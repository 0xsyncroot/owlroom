// @vitest-environment happy-dom
import { expect, it } from "vitest";
import { picturesIn, pictureOfUrl } from "./prosePictures";

it("reads the pictures that are part of the page", async () => {
  const png = pictureOfUrl("data:image/png;base64,AQI=", "");
  expect(png?.filename).toBe("image.png");
  expect((await png!.load()).size).toBe(2);
  const svg = pictureOfUrl("data:image/svg+xml;charset=utf-8,%3Csvg%2F%3E", "chart");
  expect(svg).toMatchObject({ filename: "chart", media_type: "image/svg+xml" });
  expect(await (await svg!.load()).text()).toBe("<svg/>");
  expect(pictureOfUrl("https://example.com/a.png", "")).toBeNull();
});

it("finds the one that was clicked, not the one in a link", () => {
  const box = document.createElement("div");
  box.innerHTML =
    '<img src="https://example.com/a.png"><img src="data:image/png;base64,AQ==" alt="b">' +
    '<a href="https://example.com"><img src="data:image/png;base64,AQ=="></a><p>text</p>';
  const [web, own, linked] = box.querySelectorAll("img");
  expect(picturesIn(box, own)).toMatchObject({ at: 0, pictures: [{ filename: "b" }, {}] });
  expect(picturesIn(box, web)).toBeNull();
  expect(picturesIn(box, linked)).toBeNull();
  expect(picturesIn(box, box.querySelector("p")!)).toBeNull();
});
