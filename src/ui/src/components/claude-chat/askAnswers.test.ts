import { describe, expect, it } from "vitest";
import {
  allAnswers,
  answersAtOnce,
  answerText,
  NO_PICK,
  pickOf,
  togglePick,
  writeOwn,
} from "./askAnswers";
import { question } from "./testing";

const [single] = question().questions;
const multi = { ...single, question: "Which parts?", multi_select: true };

describe("a single choice", () => {
  it("keeps the last choice, and own words instead of it", () => {
    const first = togglePick(single, NO_PICK, "SQLite");
    const second = togglePick(single, first, "Postgres");
    expect(answerText(second)).toBe("Postgres");
    expect(answerText(writeOwn(single, second, " DuckDB "))).toBe("DuckDB");
    expect(answerText(togglePick(single, writeOwn(single, second, "DuckDB"), "SQLite"))).toBe("SQLite");
  });

  it("answers at once only when it is the only question", () => {
    expect(answersAtOnce([single])).toBe(true);
    expect(answersAtOnce([single, single])).toBe(false);
    expect(answersAtOnce([multi])).toBe(false);
  });
});

describe("several choices", () => {
  it("joins them in the order of the question, own words last", () => {
    let pick = togglePick(multi, NO_PICK, "Postgres");
    pick = togglePick(multi, pick, "SQLite");
    expect(answerText(pick)).toBe("SQLite, Postgres");
    expect(answerText(writeOwn(multi, pick, "Redis"))).toBe("SQLite, Postgres, Redis");
    expect(answerText(togglePick(multi, pick, "SQLite"))).toBe("Postgres");
  });

  it("has no answer without a choice", () => {
    expect(answerText(NO_PICK)).toBeNull();
    expect(answerText(writeOwn(multi, NO_PICK, "  "))).toBeNull();
  });
});

it("finds what was picked in an answer that somebody gave", () => {
  expect(pickOf(single, "Postgres")).toEqual({ labels: ["Postgres"], own: null });
  expect(pickOf(single, "DuckDB")).toEqual({ labels: [], own: "DuckDB" });
  expect(pickOf(multi, "SQLite, Postgres, Redis")).toEqual({
    labels: ["SQLite", "Postgres"],
    own: "Redis",
  });
  for (const answer of ["SQLite", "SQLite, Postgres", "Postgres, own words, more", "SQLitefoo"]) {
    expect(answerText(pickOf(multi, answer))).toBe(answer);
  }
});

it("sends the answers together, once each question has one", () => {
  const one = { labels: ["SQLite"], own: null };
  expect(allAnswers([single, multi], { 0: one })).toBeNull();
  expect(allAnswers([single, multi], { 0: one, 1: { labels: ["Postgres"], own: "x" } })).toEqual({
    "Which database?": "SQLite",
    "Which parts?": "Postgres, x",
  });
});
