import React, { useState } from "react";
import { desktop } from "./desktop-bridge";
import { useUiLocale } from "./presentation";
import { alipayQr, wechatQr } from "./support-codes";

const kofi = "https://ko-fi.com/masterbayesian";

export function TeaCup() {
  return (
    <svg width="26" height="26" stroke="var(--a-accent)" strokeWidth="1.6" strokeLinecap="round" fill="none" viewBox="0 0 44 44" aria-hidden="true">
      <path d="M15 11c-4-4 4-5 1-9m6 10c-4-5 5-6 1-11m6 10c-3-4 4-4 1-8"/>
      <path d="M6 20q1 12 11 15h10q10-3 11-15m-21 15v2q5 2 10 0v-2m-23 3q18 6 36 0"/>
      <ellipse cx="22" cy="20" rx="16" ry="4"/>
      <path d="M10 22q11-5 24 0M12 27l5 4" opacity=".65"/>
    </svg>
  );
}

function KofiLink() {
  const [failed, setFailed] = useState(false);
  function open() {
    setFailed(false);
    if (desktop) void window.review.openLink("kofi").catch(() => setFailed(true));
    else window.open(kofi, "_blank", "noopener");
  }
  return (
    <div className="support-way support-kofi">
      <button type="button" onClick={open}>打开 Ko-fi 页面</button>
      {failed && <p role="alert"><span>网页没有打开。请在浏览器里访问：</span> <bdi>{kofi}</bdi></p>}
    </div>
  );
}

/** Two channels for the same tip; the authors share it. The local channel comes first. */
export function SupportWays() {
  const codes = (
    <div className="support-way support-codes" key="codes">
      <div className="support-code-pair">
        <figure className="support-wechat">
          <figcaption>
            <svg width="18" height="18" viewBox="0 0 24 24" aria-hidden="true">
              <path fill="#14b86a" d="M11 3C5.5 3 1 6.5 1 11c0 2.5 1.5 4.6 4 6l-1 3 3.6-1.9 2 .5C7 12.7 12.7 7 20 8c-1-3-5-5-9-5"/>
              <path fill="#14b86a" d="M17 9c3.8 0 7 2.6 7 5.8 0 1.9-1 3.4-2.8 4.6l.6 2.4-2.8-1.5c-4.4 1.1-9-1.7-9-5.5C10 11.6 13.2 9 17 9"/>
              <g fill="white"><circle cx="7" cy="9" r="1.1"/><circle cx="13.5" cy="8.4" r="1.1"/><circle cx="14.5" cy="13.5" r=".9"/><circle cx="19" cy="13.5" r=".9"/></g>
            </svg>
            微信支付
          </figcaption>
          <img src={wechatQr} width="164" height="164" alt="微信收款二维码" draggable={false} />
        </figure>
        <figure className="support-alipay">
          <figcaption>
            <svg width="18" height="18" viewBox="0 0 24 24" aria-hidden="true">
              <rect x="1" y="1" width="22" height="22" rx="5" fill="#1677ff"/>
              <path d="M11 4v5M5.7 7h12.7M6.8 10h9c-1.7 6.8-5.7 9.4-8.7 9.4-4.7 0-4.8-6.7 1.1-6.3 4.7.2 9.8 3.9 14.8 4.9" stroke="white" strokeWidth="1.7"/>
            </svg>
            支付宝
          </figcaption>
          <img src={alipayQr} width="164" height="164" alt="支付宝收款二维码" draggable={false} />
        </figure>
      </div>
    </div>
  );
  const link = <KofiLink key="kofi" />;
  return <>
    <p className="support-hint">能用微信或支付宝就直接扫码，不方便的话可以试试 Ko-fi。</p>
    {useUiLocale() === "zh-CN" ? [codes, link] : [link, codes]}
  </>;
}

export function SettingsSupport({ onClose }: { onClose: () => void }) {
  return (
    <aside className="settings-support" aria-labelledby="support-heading">
      <button className="support-close" onClick={onClose} aria-label="关闭设置">×</button>
      <h2 id="support-heading">
        <TeaCup />
        请作者喝杯茶
      </h2>
      <p>感谢你支持工作室的开发与维护。</p>
      <SupportWays />
      <p>所有功能免费，赞赏完全自愿。</p>
      <svg className="support-landscape" preserveAspectRatio="none" viewBox="0 0 300 110" aria-hidden="true">
        <defs>
          <path id="support-pine" d="M0 0l-2 7 1-1-4 7 3-1-6 8 5-1-7 8 8-2-7 7 8-2v7h2v-7l9 2-8-7 8 2-7-9 5 2-6-9 3 2-4-8 1 2Z"/>
        </defs>
        <circle cx="214" cy="46" r="22" fill="var(--a-accent)" opacity=".54"/>
        <path d="M0 53 30 44 42 48 79 33 88 32 125 54 139 50 159 55 191 40 198 43 215 52 245 38 260 40 284 26 300 22V110H0Z" opacity=".095"/>
        <path d="M0 37 24 39 46 51 58 53 87 68 125 74 168 61 177 62 194 55 205 56 234 44 246 49 271 39 300 36V110H0Z" opacity=".13"/>
        <path d="M0 77 58 72 81 78 116 84 140 80 184 85 222 75 241 72 270 54 300 51V110H0Z" opacity=".21"/>
        <path d="M0 56 17 65 34 66 64 83 105 89 131 98 149 100 184 96 216 91 265 83 300 63V110H0Z" opacity=".29"/>
        <g opacity=".45">
          <use href="#support-pine" transform="translate(11 29) scale(1.25)"/>
          <use href="#support-pine" transform="translate(28 45) scale(.86)"/>
          <use href="#support-pine" transform="translate(41 58) scale(.64)"/>
          <use href="#support-pine" transform="translate(292 35) scale(1.2)"/>
          <use href="#support-pine" transform="translate(276 50) scale(.92)"/>
          <use href="#support-pine" transform="translate(263 65) scale(.6)"/>
        </g>
        <path d="M0 62Q46 83 62 85T120 104L150 110H0ZM300 69Q257 90 229 93T166 110H300Z" opacity=".37"/>
        <path d="M99 55h66m-8 4h22m-45 32h35m-90-6h49" fill="none" stroke="var(--a-card)" strokeWidth="2" opacity=".55"/>
      </svg>
    </aside>
  );
}
