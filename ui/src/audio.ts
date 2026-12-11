// Microphone capture and audio decoding for the speaking exercise. The comparison itself
// is done by the core (speech_score); this only turns sound into mono samples.

function mono(buf: AudioBuffer): Float32Array {
  const out = new Float32Array(buf.length);
  for (let c = 0; c < buf.numberOfChannels; c++) {
    const ch = buf.getChannelData(c);
    for (let i = 0; i < out.length; i++) out[i] += ch[i] / buf.numberOfChannels;
  }
  return out;
}

export async function decodeBytes(bytes: ArrayBuffer): Promise<{ samples: Float32Array; rate: number }> {
  const ctx = new AudioContext();
  try {
    const buf = await ctx.decodeAudioData(bytes);
    return { samples: mono(buf), rate: buf.sampleRate };
  } finally {
    void ctx.close();
  }
}

export async function decodeUrl(url: string): Promise<{ samples: Float32Array; rate: number }> {
  return decodeBytes(await (await fetch(url)).arrayBuffer());
}

/** Ask for the microphone and start recording. `stop()` ends it and returns mono samples. Throws when refused. */
export async function startRecording(): Promise<{ stop: () => Promise<{ samples: Float32Array; rate: number }> }> {
  if (!navigator.mediaDevices?.getUserMedia) throw new Error("no microphone API");
  const stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false } });
  const rec = new MediaRecorder(stream);
  const chunks: Blob[] = [];
  rec.addEventListener("dataavailable", (e) => e.data.size && chunks.push(e.data));
  const done = new Promise<void>((res) => rec.addEventListener("stop", () => res()));
  rec.start();
  return {
    stop: async () => {
      rec.stop();
      await done;
      for (const t of stream.getTracks()) t.stop();
      return decodeBytes(await new Blob(chunks).arrayBuffer());
    },
  };
}
