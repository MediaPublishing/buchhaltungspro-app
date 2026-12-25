import React from 'react';
import { renderToString } from 'react-dom/server';
import { SiteHeader, SiteFooter } from './components.jsx';

console.log(JSON.stringify({ header: renderToString(<SiteHeader />), footer: renderToString(<SiteFooter />) }));
