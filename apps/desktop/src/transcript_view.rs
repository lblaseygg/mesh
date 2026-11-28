//! Virtualized transcript window for the GPUI spike.
//!
//! History is synthetic. One assistant message grows by a scripted token on
//! a timer. No provider is connected.

use std::time::Instant;

use gpui::{
    div, list, prelude::*, px, rgb, AnyElement, Context, Entity, FollowMode, ListAlignment,
    ListState, Render, Task, Window,
};
use mesh_protocol::{
    demo_stream_token, Role, TextChunk, Transcript, TranscriptMessage, STREAM_TOKENS_PER_SECOND,
    STREAM_TOKEN_INTERVAL, SYNTHETIC_HISTORY_LEN,
};

use crate::frame_meter::{FrameMeter, FrameSummary, FRAME_BUDGET_MS};

const OVERDRAW_PX: f32 = 512.0;

pub(crate) struct TranscriptView {
    transcript: Transcript,
    live_id: mesh_protocol::MessageId,
    list_state: ListState,
    stream_steps: u64,
    frame_meter: FrameMeter,
    /// Held so dropping the view cancels the timer.
    _stream: Task<()>,
}

impl TranscriptView {
    pub(crate) fn new(cx: &mut Context<'_, Self>) -> Self {
        let mut transcript = Transcript::with_synthetic_history(SYNTHETIC_HISTORY_LEN);
        let live_id = transcript.push_message(Role::Assistant, "");
        let list_state = ListState::new(transcript.len(), ListAlignment::Bottom, px(OVERDRAW_PX));
        list_state.set_follow_mode(FollowMode::Tail);

        let stream = cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(STREAM_TOKEN_INTERVAL).await;
            let alive = this
                .update(cx, |view, cx| {
                    view.append_stream_token(cx);
                })
                .is_ok();
            if !alive {
                break;
            }
        });

        Self {
            transcript,
            live_id,
            list_state,
            stream_steps: 0,
            frame_meter: FrameMeter::new(),
            _stream: stream,
        }
    }

    fn append_stream_token(&mut self, cx: &mut Context<'_, Self>) {
        let token = demo_stream_token(self.stream_steps);
        self.stream_steps += 1;
        self.transcript
            .append_chunk(self.live_id, TextChunk::new(token))
            .expect("live transcript message exists");
        let live_index = self.transcript.len() - 1;
        // Height of the streaming row changes. Count stays the same.
        self.list_state.remeasure_items(live_index..live_index + 1);
        cx.notify();
    }

    fn log_summary(&self, summary: &FrameSummary) {
        let pinned = self.list_state.is_following_tail();
        let live_chars = self
            .transcript
            .message(self.live_id)
            .map(TranscriptMessage::text_len)
            .unwrap_or(0);
        eprintln!(
            "mesh-desktop frame mean={mean:.1}ms p95={p95:.1}ms max={max:.1}ms fps={fps:.0} over_budget={over}/{frames} pinned={pinned} tokens={tokens} live_chars={live_chars}",
            mean = summary.mean_ms,
            p95 = summary.p95_ms,
            max = summary.max_ms,
            fps = summary.fps,
            over = summary.over_budget,
            frames = summary.frames,
            tokens = self.stream_steps,
        );
    }
}

impl Render for TranscriptView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let now = Instant::now();
        self.frame_meter.record(now);
        if let Some(summary) = self.frame_meter.take_summary(now) {
            self.log_summary(&summary);
        }

        let pinned = self.list_state.is_following_tail();
        let live_chars = self
            .transcript
            .message(self.live_id)
            .map(TranscriptMessage::text_len)
            .unwrap_or(0);
        let stats_line = match self.frame_meter.last_stats() {
            Some(stats) => format!(
                "last {last:.1} ms · mean {mean:.1} · p95 {p95:.1} · max {max:.1} · {fps:.0} fps · budget {budget:.1} ms · {over} over in {samples}",
                last = stats.last_ms,
                mean = stats.mean_ms,
                p95 = stats.p95_ms,
                max = stats.max_ms,
                fps = stats.fps,
                budget = FRAME_BUDGET_MS,
                over = stats.over_budget,
                samples = stats.samples,
            ),
            None => format!("waiting for a second frame · budget {FRAME_BUDGET_MS:.1} ms"),
        };
        let status_line = format!(
            "{history} history · 1 live · {rate}/s target · {tokens} tokens · {live_chars} live chars · {pin}",
            history = SYNTHETIC_HISTORY_LEN,
            rate = STREAM_TOKENS_PER_SECOND,
            tokens = self.stream_steps,
            pin = if pinned { "pinned" } else { "scrolled up" },
        );

        let view: Entity<Self> = cx.entity();
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x1b1b1f))
            .text_color(rgb(0xe8e8ee))
            .child(header(status_line, stats_line))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .overflow_hidden()
                    .child(
                        list(self.list_state.clone(), move |index, _window, cx| {
                            render_row(view.read(cx), index)
                        })
                        .size_full(),
                    ),
            )
    }
}

fn header(status_line: String, stats_line: String) -> impl IntoElement {
    div()
        .w_full()
        .flex_none()
        .flex()
        .flex_col()
        .gap_1()
        .px_4()
        .py_3()
        .bg(rgb(0x25252b))
        .border_b_1()
        .border_color(rgb(0x34343c))
        .child(div().text_sm().child("Mesh transcript"))
        .child(div().text_xs().text_color(rgb(0x9a9aa3)).child(status_line))
        .child(div().text_xs().text_color(rgb(0xc5d4ea)).child(stats_line))
}

fn render_row(view: &TranscriptView, index: usize) -> AnyElement {
    match view.transcript.get(index) {
        Some(message) => message_row(message, index),
        None => div()
            .id(index)
            .w_full()
            .px_4()
            .py_2()
            .text_xs()
            .text_color(rgb(0x9a9aa3))
            .child("missing row")
            .into_any_element(),
    }
}

fn message_row(message: &TranscriptMessage, index: usize) -> AnyElement {
    let role = message.role();
    let body = if message.text().is_empty() {
        "…".to_string()
    } else {
        message.text().to_string()
    };
    div()
        .id(index)
        .w_full()
        .flex()
        .flex_col()
        .gap_1()
        .px_4()
        .py_2()
        .bg(rgb(role_background(role)))
        .border_b_1()
        .border_color(rgb(0x2e2e36))
        .child(
            div()
                .text_xs()
                .text_color(rgb(role_accent(role)))
                .child(role.as_str()),
        )
        .child(div().text_sm().text_color(rgb(0xe8e8ee)).child(body))
        .into_any_element()
}

fn role_background(role: Role) -> u32 {
    match role {
        Role::User => 0x24242c,
        Role::Assistant => 0x1b1b1f,
        Role::System => 0x2c281f,
    }
}

fn role_accent(role: Role) -> u32 {
    match role {
        Role::User => 0x8eb6ff,
        Role::Assistant => 0x9ddea5,
        Role::System => 0xe2c27a,
    }
}
