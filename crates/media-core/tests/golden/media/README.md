# Media samples

Synthetic clips made with ffmpeg's test sources; nothing here comes from YouTube.

- `video-*.mp4`, `audio-*.m4a`: fragmented single-track MP4, the shape YouTube serves. `video-av1.mp4` has a
  temporal delimiter OBU (`12 00`) in front of every sample, as YouTube's files do.
- `progressive.mp4`: an ordinary MP4, which the muxer must refuse.
- `packets-*.csv`: `pts,dts,duration,size,flags,md5` per packet, read by ffprobe from an
  `ffmpeg -c copy` merge of the same inputs. `K` marks a keyframe, `D` a packet hidden by the edit list.
- `tag-*`: ordinary files titled `Raw Title` by `Raw Uploader`, for the tagger. `tag-audio.m4a` and `tag-video.mp4`
  carry two chapters.
