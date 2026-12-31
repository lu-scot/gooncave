import { configureViews } from 'lus-design/api';

import { api, API_BASE } from './api';

configureViews({ mediaBase: API_BASE, actions: api });
