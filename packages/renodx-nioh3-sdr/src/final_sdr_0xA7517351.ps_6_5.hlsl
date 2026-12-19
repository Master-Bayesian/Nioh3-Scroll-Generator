// The native SDR pass samples linear BT.709 after UI composition.
Texture2D<float4> sScreen : register(t0);
SamplerState __smpsScreen : register(s0);
float4 main(noperspective float4 pos : SV_Position, linear float2 uv : TEXCOORD) : SV_Target {
  float4 pixel = sScreen.Sample(__smpsScreen, uv);
  return float4(pow(saturate(pixel.rgb), 1.f / 2.2f), pixel.a);
}
