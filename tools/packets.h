/* Interleave compressed packets before decoding a self-contained HLS segment.
 * In fragmented MP4 all frames of one track may precede any samples from
 * the other. Keep per-track decode order and merge on their decode clocks.
 * No uncompressed frames are queued. */
#define SKY_MAX_PACKETS 4096
typedef struct {
    AVPacket *v[SKY_MAX_PACKETS], *a[SKY_MAX_PACKETS];
    int vi, vn, ai, an;
} SkyPackets;

static void sky_clear(SkyPackets *q) {
    for (; q->vi < q->vn; ++q->vi) av_packet_free(&q->v[q->vi]);
    for (; q->ai < q->an; ++q->ai) av_packet_free(&q->a[q->ai]);
}

static int sky_collect(SkyPackets *q, AVFormatContext *ctx, int video, int audio) {
    size_t bytes = 0;
    for (int i = 0; i < SKY_MAX_PACKETS; ++i) {
        AVPacket *p = av_packet_alloc();
        if (!p) return -1;
        int ret = av_read_frame(ctx, p);
        if (ret < 0) {
            av_packet_free(&p);
            return ret == AVERROR_EOF && q->vn ? 0 : -1;
        }
        if (p->size < 0 || (bytes += (size_t)p->size) > 7 * 1024 * 1024) {
            av_packet_free(&p);
            return -1;
        }
        if (p->stream_index == video) q->v[q->vn++] = p;
        else if (p->stream_index == audio) q->a[q->an++] = p;
        else av_packet_free(&p);
    }
    return -1;
}

static int64_t sky_ms(AVFormatContext *c, const AVPacket *p) {
    int64_t t = p->dts == AV_NOPTS_VALUE ? p->pts : p->dts;
    if (t == AV_NOPTS_VALUE) return 0;
    return av_rescale_q(t, c->streams[p->stream_index]->time_base, (AVRational){1,1000});
}

static int sky_take(SkyPackets *q, AVFormatContext *ctx, AVPacket *pkt) {
    if (q->vi == q->vn && q->ai == q->an) return AVERROR_EOF;
    int sound = q->vi == q->vn;
    if (!sound && q->ai < q->an) {
        int64_t v = sky_ms(ctx, q->v[q->vi]);
        int64_t a = sky_ms(ctx, q->a[q->ai]);
        sound = a <= v || (v < INT64_MAX-45 && a <= v+45);
    }
    AVPacket **entry = sound ? &q->a[q->ai++] : &q->v[q->vi++];
    av_packet_move_ref(pkt, *entry);
    av_packet_free(entry);
    return 0;
}
