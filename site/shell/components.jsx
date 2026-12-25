import React from 'react';
import { Header } from '@ainauten/ui/Header';
import { Footer } from '@ainauten/ui/Footer';

export function SiteHeader() {
  return <Header product="BUCHHALTUNGSPRO" locale="de" logoHref="/" logoSrc="/assets/nauti-logo.png"
    showLanguageToggle={false}
    localNav={[
      { label: 'Rundgang', href: '/#rundgang' },
      { label: 'E-Rechnung', href: '/#e-rechnung' },
      { label: 'Sicherung', href: '/#sicherung' },
      { label: 'Grenzen', href: '/#grenzen' },
    ]} />;
}

export function SiteFooter() {
  return <Footer locale="de" showAppMap showNewsletter={false} />;
}
