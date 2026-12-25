import React from 'react';
import { hydrateRoot } from 'react-dom/client';
import { SiteHeader, SiteFooter } from './components.jsx';

hydrateRoot(document.querySelector('#ainauten-header'), <SiteHeader />);
hydrateRoot(document.querySelector('#ainauten-footer'), <SiteFooter />);
